use crate::emoji::EmojiAtlas;
use crate::i18n::{self, LanguagePref};
use crate::media::{self, MediaAttachment, MediaCache};
use crate::net::{self, NetEvent, NetHandle, ReplyRef};
use chrono::Local;
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::path::PathBuf;
#[cfg(not(target_os = "android"))]
use std::sync::mpsc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

const GENERAL_CHAT_ID: &str = "__general__";
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const MAX_MESSAGES_PER_CHAT: usize = 500;
const PEER_TIMEOUT: Duration = Duration::from_secs(9);
const TOAST_DURATION: Duration = Duration::from_millis(4500);
const REACTION_EMOJIS: &[&str] = &["👍", "❤️", "😂", "😮", "😢", "🔥"];

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum BaseTheme {
    Dark,
    Light,
    Amoled,
}

impl BaseTheme {
    fn all() -> [BaseTheme; 3] {
        [BaseTheme::Dark, BaseTheme::Light, BaseTheme::Amoled]
    }

    fn label(self) -> &'static str {
        let s = i18n::tr();
        match self {
            BaseTheme::Dark => &s.theme_dark,
            BaseTheme::Light => &s.theme_light,
            BaseTheme::Amoled => &s.theme_amoled,
        }
    }

    fn is_dark(self) -> bool {
        !matches!(self, BaseTheme::Light)
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccentColor {
    Blue,
    Green,
    Purple,
    Orange,
    Pink,
    Teal,
}

impl AccentColor {
    fn all() -> [AccentColor; 6] {
        [
            AccentColor::Blue,
            AccentColor::Green,
            AccentColor::Purple,
            AccentColor::Orange,
            AccentColor::Pink,
            AccentColor::Teal,
        ]
    }

    fn label(self) -> &'static str {
        let s = i18n::tr();
        match self {
            AccentColor::Blue => &s.accent_blue,
            AccentColor::Green => &s.accent_green,
            AccentColor::Purple => &s.accent_purple,
            AccentColor::Orange => &s.accent_orange,
            AccentColor::Pink => &s.accent_pink,
            AccentColor::Teal => &s.accent_teal,
        }
    }

    fn color(self, dark: bool) -> egui::Color32 {
        match (self, dark) {
            (AccentColor::Blue, true) => egui::Color32::from_rgb(82, 136, 193),
            (AccentColor::Blue, false) => egui::Color32::from_rgb(65, 159, 217),
            (AccentColor::Green, true) => egui::Color32::from_rgb(67, 173, 108),
            (AccentColor::Green, false) => egui::Color32::from_rgb(53, 158, 92),
            (AccentColor::Purple, true) => egui::Color32::from_rgb(145, 108, 224),
            (AccentColor::Purple, false) => egui::Color32::from_rgb(125, 88, 206),
            (AccentColor::Orange, true) => egui::Color32::from_rgb(230, 140, 62),
            (AccentColor::Orange, false) => egui::Color32::from_rgb(218, 120, 42),
            (AccentColor::Pink, true) => egui::Color32::from_rgb(224, 96, 142),
            (AccentColor::Pink, false) => egui::Color32::from_rgb(212, 76, 126),
            (AccentColor::Teal, true) => egui::Color32::from_rgb(58, 178, 186),
            (AccentColor::Teal, false) => egui::Color32::from_rgb(40, 154, 162),
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct AppSettings {
    device_id: String,
    device_name: String,
    avatar_hash: Option<String>,
    language: LanguagePref,
    theme: BaseTheme,
    accent: AccentColor,
    notifications_enabled: bool,
    notification_preview: bool,
    os_notifications: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            device_id: net::generate_peer_id(),
            device_name: default_device_name(),
            avatar_hash: None,
            language: LanguagePref::System,
            theme: BaseTheme::Dark,
            accent: AccentColor::Blue,
            notifications_enabled: true,
            notification_preview: true,
            os_notifications: true,
        }
    }
}

impl AppSettings {
    fn load(path: &Option<PathBuf>) -> Self {
        let mut changed = false;
        let mut settings = path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str::<AppSettings>(&s).ok())
            .unwrap_or_else(|| {
                changed = true;
                AppSettings::default()
            });
        if settings.device_id.trim().is_empty() {
            settings.device_id = net::generate_peer_id();
            changed = true;
        }
        if settings.device_name.trim().is_empty() {
            settings.device_name = default_device_name();
            changed = true;
        }
        if changed {
            settings.save(path);
        }
        settings
    }

    fn save(&self, path: &Option<PathBuf>) {
        let Some(p) = path else {
            return;
        };
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(p, json);
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
struct SavedPeer {
    id: String,
    name: String,
    addr: String,
    #[serde(default)]
    avatar_hash: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
struct SavedMessage {
    msg_id: u64,
    sender_id: String,
    sender_name: String,
    text: String,
    time: String,
    outgoing: bool,
    #[serde(default)]
    failed: bool,
    #[serde(default)]
    delivered: bool,
    #[serde(default)]
    edited: bool,
    #[serde(default)]
    reactions: HashMap<String, Vec<String>>,
    #[serde(default)]
    reply_to: Option<ReplyRef>,
    #[serde(default)]
    media: Option<MediaAttachment>,
}

#[derive(Serialize, Deserialize, Default)]
struct ChatHistory {
    #[serde(default)]
    peers: Vec<SavedPeer>,
    #[serde(default)]
    messages: HashMap<String, Vec<SavedMessage>>,
}

impl ChatHistory {
    fn load(path: &Option<PathBuf>) -> Self {
        path.as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str::<ChatHistory>(&s).ok())
            .unwrap_or_default()
    }

    fn save(&self, path: &Option<PathBuf>) {
        let Some(p) = path else {
            return;
        };
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string(self) {
            let _ = std::fs::write(p, json);
        }
    }
}

fn default_device_name() -> String {
    let s = i18n::tr();
    let fallback = if cfg!(target_os = "android") {
        s.default_phone.as_str()
    } else {
        s.default_member.as_str()
    };
    std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| fallback.to_owned())
}

#[derive(Clone, Copy)]
struct Palette {
    bg_chat: egui::Color32,
    bg_panel: egui::Color32,
    bg_input: egui::Color32,
    bg_hover: egui::Color32,
    bg_selected: egui::Color32,
    bubble_out: egui::Color32,
    bubble_in: egui::Color32,
    accent: egui::Color32,
    text: egui::Color32,
    text_muted: egui::Color32,
    text_on_selected_muted: egui::Color32,
    time_out: egui::Color32,
    divider: egui::Color32,
    online: egui::Color32,
    danger: egui::Color32,
}

impl Palette {
    fn from_settings(theme: BaseTheme, accent_kind: AccentColor) -> Self {
        let accent = accent_kind.color(theme.is_dark());
        let online = egui::Color32::from_rgb(77, 205, 94);
        match theme {
            BaseTheme::Dark => {
                let bg_panel = egui::Color32::from_rgb(23, 33, 43);
                Self {
                    bg_chat: egui::Color32::from_rgb(14, 22, 33),
                    bg_panel,
                    bg_input: egui::Color32::from_rgb(36, 47, 61),
                    bg_hover: egui::Color32::from_rgb(32, 43, 54),
                    bg_selected: mix(bg_panel, accent, 0.48),
                    bubble_out: mix(bg_panel, accent, 0.45),
                    bubble_in: egui::Color32::from_rgb(24, 37, 51),
                    accent,
                    text: egui::Color32::from_rgb(245, 245, 245),
                    text_muted: egui::Color32::from_rgb(127, 145, 164),
                    text_on_selected_muted: egui::Color32::from_rgb(215, 230, 245),
                    time_out: mix(accent, egui::Color32::WHITE, 0.55),
                    divider: egui::Color32::from_rgb(16, 25, 33),
                    online,
                    danger: egui::Color32::from_rgb(224, 90, 90),
                }
            }
            BaseTheme::Amoled => {
                let bg_panel = egui::Color32::from_rgb(12, 12, 15);
                Self {
                    bg_chat: egui::Color32::from_rgb(0, 0, 0),
                    bg_panel,
                    bg_input: egui::Color32::from_rgb(26, 26, 32),
                    bg_hover: egui::Color32::from_rgb(22, 22, 28),
                    bg_selected: mix(bg_panel, accent, 0.45),
                    bubble_out: mix(egui::Color32::from_rgb(16, 16, 22), accent, 0.42),
                    bubble_in: egui::Color32::from_rgb(22, 22, 28),
                    accent,
                    text: egui::Color32::from_rgb(245, 245, 245),
                    text_muted: egui::Color32::from_rgb(140, 145, 156),
                    text_on_selected_muted: egui::Color32::from_rgb(220, 230, 245),
                    time_out: mix(accent, egui::Color32::WHITE, 0.55),
                    divider: egui::Color32::from_rgb(30, 30, 36),
                    online,
                    danger: egui::Color32::from_rgb(230, 95, 95),
                }
            }
            BaseTheme::Light => Self {
                bg_chat: egui::Color32::from_rgb(231, 235, 240),
                bg_panel: egui::Color32::WHITE,
                bg_input: egui::Color32::from_rgb(241, 243, 245),
                bg_hover: egui::Color32::from_rgb(242, 245, 248),
                bg_selected: accent,
                bubble_out: mix(egui::Color32::WHITE, accent, 0.18),
                bubble_in: egui::Color32::WHITE,
                accent,
                text: egui::Color32::from_rgb(28, 36, 43),
                text_muted: egui::Color32::from_rgb(112, 124, 136),
                text_on_selected_muted: egui::Color32::from_rgb(235, 245, 255),
                time_out: mix(accent, egui::Color32::BLACK, 0.25),
                divider: egui::Color32::from_rgb(220, 223, 227),
                online,
                danger: egui::Color32::from_rgb(217, 72, 72),
            },
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum KbPage {
    Ru,
    En,
    Num,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum KbTarget {
    Chat,
    Name,
}

struct Peer {
    id: String,
    name: String,
    addr: SocketAddr,
    last_seen: Instant,
    online: bool,
    avatar_hash: Option<String>,
}

#[derive(Clone)]
struct ChatMessage {
    msg_id: u64,
    sender_id: String,
    sender_name: String,
    text: String,
    time: String,
    outgoing: bool,
    failed: bool,
    delivered: bool,
    edited: bool,
    reactions: HashMap<String, Vec<String>>,
    reply_to: Option<ReplyRef>,
    media: Option<MediaAttachment>,
    created_at: Instant,
}

struct NotificationToast {
    chat_id: String,
    title: String,
    body: String,
    shown_at: Instant,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NativeImeTarget {
    Chat = 0,
    Name = 1,
    ManualAddr = 2,
    Edit = 3,
    MsgSearch = 4,
    ChatSearch = 5,
}

pub struct NativeImeColors {
    pub bg: u32,
    pub input_bg: u32,
    pub text: u32,
    pub hint: u32,
    pub accent: u32,
}

pub struct NativeImePoll {
    pub target: NativeImeTarget,
    pub text: String,
    pub is_open: bool,
    pub submitted: bool,
    pub closed: bool,
}

pub trait NativeImeBridge {
    fn show(
        &self,
        initial_text: &str,
        hint: &str,
        submit_label: &str,
        target: NativeImeTarget,
        colors: NativeImeColors,
    );
    fn hide(&self);
    fn poll(&self) -> Option<NativeImePoll>;
    fn move_to_background(&self) {}
    fn pick_avatar(&self) {}
    fn poll_picked_avatar(&self) -> Option<PathBuf> {
        None
    }
    fn pick_media(&self) {}
    fn pick_file(&self) {}
    fn poll_picked_media(&self) -> Option<String> {
        None
    }
    fn open_external_media(&self, _filename: &str, _mime: &str) {}
    fn has_gallery_permission(&self) -> bool {
        true
    }
    fn request_gallery_permission(&self) {}
    fn open_app_settings(&self) {}
    fn load_android_gallery(&self) {}
    fn poll_android_gallery(&self) -> Option<String> {
        None
    }
    fn send_android_gallery_items(&self, _spec_list: &str) {}
    fn bottom_inset_dp(&self) -> f32 {
        0.0
    }
    fn check_update(&self) {}
    fn poll_update_check(&self) -> Option<String> {
        None
    }
    fn download_and_install_update(&self, _url: &str) {}
    fn poll_update_progress(&self) -> Option<(i32, String)> {
        None
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AttachTab {
    Media,
    Files,
}

#[derive(Clone, Debug)]
struct GalleryItem {
    uri: String,
    kind: String,
    name: String,
    _size_bytes: u64,
    duration: String,
    thumb_path: PathBuf,
    is_android_uri: bool,
}

#[derive(Clone, Debug)]
enum UpdateState {
    Idle,
    Checking { manual: bool },
    UpToDate,
    Available { version: String, download_url: String },
    Downloading { version: String, progress: i32 },
    Error(String),
}

fn color_to_argb(c: egui::Color32) -> u32 {
    ((c.a() as u32) << 24) | ((c.r() as u32) << 16) | ((c.g() as u32) << 8) | (c.b() as u32)
}

#[derive(Default)]
struct UiActions {
    select_chat: Option<String>,
    open_settings: bool,
    go_back: bool,
    copy_text: Option<String>,
    do_send: bool,
    do_connect: bool,
    save_name: bool,
    set_language: Option<LanguagePref>,
    set_theme: Option<BaseTheme>,
    set_accent: Option<AccentColor>,
    save_settings: bool,
    clear_history: bool,
    test_notification: bool,
    toast_open_chat: Option<String>,
    toast_dismiss: bool,
    request_system_ime: Option<NativeImeTarget>,
    hide_system_ime: bool,
    open_msg_actions: Option<(u64, String, bool)>,
    close_msg_actions: bool,
    start_edit_msg: Option<(String, u64, String)>,
    cancel_edit_msg: bool,
    delete_msg: Option<(String, u64)>,
    toggle_reaction: Option<(String, u64, String)>,
    toggle_kb: Option<KbTarget>,
    hide_kb: bool,
    kb_insert: Option<String>,
    kb_backspace: bool,
    kb_toggle_shift: bool,
    kb_set_page: Option<KbPage>,
    pick_avatar: bool,
    clear_avatar: bool,
    toggle_emoji_picker: bool,
    insert_emoji: Option<String>,
    check_update: bool,
    install_update: bool,
    dismiss_update_banner: bool,
    pick_media: bool,
    pick_file: bool,
    toggle_attach_panel: bool,
    send_local_attachment: Option<(PathBuf, bool)>,
    request_gallery_perm: bool,
    open_app_settings: bool,
    send_selected_gallery: bool,
    start_reply: Option<(String, ReplyRef)>,
    cancel_reply: bool,
    toggle_msg_search: bool,
    open_media_viewer: Option<MediaAttachment>,
    open_external_media: Option<MediaAttachment>,
    close_media_viewer: bool,
}

pub struct LanGramApp {
    net: NetHandle,
    rx: Receiver<NetEvent>,
    settings: AppSettings,
    settings_path: Option<PathBuf>,
    data_dir: Option<PathBuf>,
    history_path: Option<PathBuf>,
    history_dirty: bool,
    name_draft: String,
    show_settings: bool,
    settings_return_to_chat: bool,
    mobile_in_chat: bool,
    last_is_mobile: bool,
    selected_chat: String,
    draft: String,
    drafts: HashMap<String, String>,
    replying_to: Option<(String, ReplyRef)>,
    chat_search: String,
    show_msg_search: bool,
    msg_search: String,
    focus_msg_search: bool,
    editing_msg: Option<(String, u64)>,
    edit_draft: String,
    msg_action_target: Option<(String, u64, String, bool)>,
    focus_input: bool,
    manual_addr: String,
    status_notice: Option<(String, bool, Instant)>,
    toast: Option<NotificationToast>,
    last_title_unread: usize,
    peers: HashMap<String, Peer>,
    messages: HashMap<String, VecDeque<ChatMessage>>,
    unread: HashMap<String, usize>,
    native_ime: Option<Box<dyn NativeImeBridge>>,
    os_notify_callback: Option<net::BgNotifyFn>,
    ime_open: bool,
    last_probe: HashMap<SocketAddr, Instant>,
    last_gossip: Option<Instant>,
    show_soft_kb: bool,
    show_emoji_picker: bool,
    show_attach_panel: bool,
    attach_tab: AttachTab,
    gallery_items: Vec<GalleryItem>,
    gallery_selected: Vec<usize>,
    gallery_perm_granted: bool,
    gallery_perm_requested: bool,
    gallery_loading: bool,
    picker_file_items: Vec<media::LocalPickerEntry>,
    kb_target: KbTarget,
    kb_page: KbPage,
    kb_shift: bool,
    swipe_origin: Option<egui::Pos2>,
    emoji_atlas: EmojiAtlas,
    avatar_textures: HashMap<String, egui::TextureHandle>,
    avatar_req_at: HashMap<String, (String, Instant)>,
    desktop_avatar_rx: Option<Receiver<PathBuf>>,
    update_state: UpdateState,
    update_banner_dismissed: bool,
    update_auto_started: bool,
    started_at: Instant,
    desktop_update_check_rx: Option<Receiver<String>>,
    desktop_update_dl_rx: Option<Receiver<Result<(), String>>>,
    media_cache: MediaCache,
    media_viewer: Option<MediaAttachment>,
    desktop_media_rx: Option<Receiver<(PathBuf, bool)>>,
}

impl LanGramApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        settings_path: Option<PathBuf>,
        data_dir: Option<PathBuf>,
        native_ime: Option<Box<dyn NativeImeBridge>>,
        os_notify_callback: Option<net::BgNotifyFn>,
    ) -> Self {
        let sys_lang = i18n::detect_system_language();
        i18n::set_active_language(sys_lang);

        install_system_font(&cc.egui_ctx);

        let settings = AppSettings::load(&settings_path);
        i18n::set_active_language(settings.language.resolve(sys_lang));

        let (net, rx) = NetHandle::start(
            settings.device_name.clone(),
            settings.device_id.clone(),
            cc.egui_ctx.clone(),
        )
        .unwrap_or_else(|_| panic!("{}", i18n::tr().err_net_start));

        if let Some(cb) = &os_notify_callback {
            net.set_bg_notify(std::sync::Arc::clone(cb));
        }
        net.set_os_notify_prefs(
            settings.notifications_enabled && settings.os_notifications,
            settings.notification_preview,
        );

        let history_path = data_dir
            .as_ref()
            .map(|d| d.join(format!("history_{}.json", net.network_key())));
        let saved = ChatHistory::load(&history_path);

        let offline_time = Instant::now()
            .checked_sub(PEER_TIMEOUT)
            .unwrap_or_else(Instant::now);
        let mut peers = HashMap::new();
        for sp in saved.peers {
            if sp.id == net.my_id {
                continue;
            }
            if let Ok(addr) = sp.addr.parse::<SocketAddr>() {
                peers.insert(
                    sp.id.clone(),
                    Peer {
                        id: sp.id,
                        name: sp.name,
                        addr,
                        last_seen: offline_time,
                        online: false,
                        avatar_hash: sp.avatar_hash,
                    },
                );
            }
        }

        let old_instant = Instant::now()
            .checked_sub(Duration::from_secs(10))
            .unwrap_or_else(Instant::now);
        let mut messages: HashMap<String, VecDeque<ChatMessage>> = HashMap::new();
        for (chat_id, list) in saved.messages {
            let mut dq = VecDeque::with_capacity(list.len().min(MAX_MESSAGES_PER_CHAT));
            for m in list {
                dq.push_back(ChatMessage {
                    msg_id: m.msg_id,
                    sender_id: m.sender_id,
                    sender_name: m.sender_name,
                    text: m.text,
                    time: m.time,
                    outgoing: m.outgoing,
                    failed: m.failed,
                    delivered: m.delivered,
                    edited: m.edited,
                    reactions: m.reactions,
                    reply_to: m.reply_to,
                    media: m.media,
                    created_at: old_instant,
                });
                while dq.len() > MAX_MESSAGES_PER_CHAT {
                    dq.pop_front();
                }
            }
            messages.insert(chat_id, dq);
        }

        let mut avatar_textures: HashMap<String, egui::TextureHandle> = HashMap::new();
        let mut settings = settings;
        if let Some(dir) = &data_dir {
            let my_av_path = dir.join("my_avatar.png");
            if let Ok(bytes) = std::fs::read(&my_av_path) {
                let hash = compute_avatar_hash(&bytes);
                if let Some(tex) = load_circular_avatar_texture(
                    &cc.egui_ctx,
                    &format!("avatar_{}", net.my_id),
                    &bytes,
                ) {
                    avatar_textures.insert(net.my_id.clone(), tex);
                    settings.avatar_hash = Some(hash.clone());
                    net.set_avatar(Some((hash, bytes)), Vec::new());
                }
            }
            let av_dir = dir.join("avatars");
            for peer_id in peers.keys() {
                let p = av_dir.join(format!("{}.png", sanitize_avatar_id(peer_id)));
                if let Ok(bytes) = std::fs::read(&p) {
                    if let Some(tex) = load_circular_avatar_texture(
                        &cc.egui_ctx,
                        &format!("avatar_{}", peer_id),
                        &bytes,
                    ) {
                        avatar_textures.insert(peer_id.clone(), tex);
                    }
                }
            }
        }

        let app = Self {
            net,
            rx,
            name_draft: settings.device_name.clone(),
            settings,
            settings_path,
            data_dir,
            history_path,
            history_dirty: false,
            show_settings: false,
            settings_return_to_chat: false,
            mobile_in_chat: false,
            last_is_mobile: false,
            selected_chat: GENERAL_CHAT_ID.to_owned(),
            draft: String::new(),
            drafts: HashMap::new(),
            replying_to: None,
            chat_search: String::new(),
            show_msg_search: false,
            msg_search: String::new(),
            focus_msg_search: false,
            editing_msg: None,
            edit_draft: String::new(),
            msg_action_target: None,
            focus_input: false,
            manual_addr: String::new(),
            status_notice: None,
            toast: None,
            last_title_unread: 0,
            peers,
            messages,
            unread: HashMap::new(),
            native_ime,
            os_notify_callback,
            ime_open: false,
            last_probe: HashMap::new(),
            last_gossip: None,
            show_soft_kb: false,
            show_emoji_picker: false,
            show_attach_panel: false,
            attach_tab: AttachTab::Media,
            gallery_items: Vec::new(),
            gallery_selected: Vec::new(),
            gallery_perm_granted: false,
            gallery_perm_requested: false,
            gallery_loading: false,
            picker_file_items: Vec::new(),
            kb_target: KbTarget::Chat,
            kb_page: KbPage::Ru,
            kb_shift: false,
            swipe_origin: None,
            emoji_atlas: EmojiAtlas::new(),
            avatar_textures,
            avatar_req_at: HashMap::new(),
            desktop_avatar_rx: None,
            update_state: UpdateState::Idle,
            update_banner_dismissed: false,
            update_auto_started: false,
            started_at: Instant::now(),
            desktop_update_check_rx: None,
            desktop_update_dl_rx: None,
            media_cache: MediaCache::new(),
            media_viewer: None,
            desktop_media_rx: None,
        };
        app.apply_visuals(&cc.egui_ctx);
        app
    }

    fn save_history(&self) {
        let peers: Vec<SavedPeer> = self
            .peers
            .values()
            .map(|p| SavedPeer {
                id: p.id.clone(),
                name: p.name.clone(),
                addr: p.addr.to_string(),
                avatar_hash: p.avatar_hash.clone(),
            })
            .collect();
        let messages: HashMap<String, Vec<SavedMessage>> = self
            .messages
            .iter()
            .map(|(chat_id, dq)| {
                let vec = dq
                    .iter()
                    .map(|m| SavedMessage {
                        msg_id: m.msg_id,
                        sender_id: m.sender_id.clone(),
                        sender_name: m.sender_name.clone(),
                        text: m.text.clone(),
                        time: m.time.clone(),
                        outgoing: m.outgoing,
                        failed: m.failed,
                        delivered: m.delivered,
                        edited: m.edited,
                        reactions: m.reactions.clone(),
                        reply_to: m.reply_to.clone(),
                        media: m.media.clone(),
                    })
                    .collect();
                (chat_id.clone(), vec)
            })
            .collect();
        ChatHistory { peers, messages }.save(&self.history_path);
    }

    fn total_saved_messages(&self) -> usize {
        self.messages.values().map(|q| q.len()).sum()
    }

    fn open_native_ime(&mut self, target: NativeImeTarget) {
        let Some(bridge) = &self.native_ime else {
            return;
        };
        let pal = self.palette();
        let colors = NativeImeColors {
            bg: color_to_argb(pal.bg_panel),
            input_bg: color_to_argb(pal.bg_input),
            text: color_to_argb(pal.text),
            hint: color_to_argb(pal.text_muted),
            accent: color_to_argb(pal.accent),
        };
        let s = i18n::tr();
        let (initial, hint, submit) = match target {
            NativeImeTarget::Chat => (
                self.draft.as_str(),
                s.write_message_hint.as_str(),
                s.send_short.as_str(),
            ),
            NativeImeTarget::Name => (
                self.name_draft.as_str(),
                s.device_name_section.as_str(),
                "OK",
            ),
            NativeImeTarget::ManualAddr => (
                self.manual_addr.as_str(),
                s.manual_addr_hint.as_str(),
                "+",
            ),
            NativeImeTarget::Edit => (
                self.edit_draft.as_str(),
                s.edit_message_hint.as_str(),
                s.save_short.as_str(),
            ),
            NativeImeTarget::MsgSearch => (
                self.msg_search.as_str(),
                s.search_messages_hint.as_str(),
                s.ime_find_btn.as_str(),
            ),
            NativeImeTarget::ChatSearch => (
                self.chat_search.as_str(),
                s.search_chats_hint.as_str(),
                s.ime_find_btn.as_str(),
            ),
        };
        bridge.show(initial, hint, submit, target, colors);
        self.ime_open = true;
    }

    fn hide_native_ime(&mut self) {
        if let Some(bridge) = &self.native_ime {
            bridge.hide();
        }
        self.ime_open = false;
    }

    fn share_online_peers(&mut self) {
        let online: Vec<(String, SocketAddr, net::PeerInfo)> = self
            .peers
            .values()
            .filter(|p| p.online)
            .map(|p| {
                (
                    p.id.clone(),
                    p.addr,
                    net::PeerInfo {
                        id: p.id.clone(),
                        name: p.name.clone(),
                        ip: p.addr.ip().to_string(),
                        tcp_port: p.addr.port(),
                    },
                )
            })
            .collect();
        if online.len() < 2 {
            return;
        }
        for (target_id, target_addr, _) in &online {
            let others: Vec<net::PeerInfo> = online
                .iter()
                .filter(|(id, addr, _)| id != target_id && !addr.ip().is_loopback())
                .map(|(_, _, info)| info.clone())
                .collect();
            if !others.is_empty() {
                self.net.share_peers(*target_addr, others);
            }
        }
        self.last_gossip = Some(Instant::now());
    }

    fn palette(&self) -> Palette {
        Palette::from_settings(self.settings.theme, self.settings.accent)
    }

    fn apply_visuals(&self, ctx: &egui::Context) {
        let pal = self.palette();
        let mut visuals = if self.settings.theme.is_dark() {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        visuals.panel_fill = pal.bg_panel;
        visuals.window_fill = pal.bg_panel;
        visuals.selection.bg_fill = pal.accent;
        visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, pal.text);
        ctx.set_visuals(visuals);
    }

    fn chat_targets(&self, chat_id: &str) -> (bool, Vec<SocketAddr>) {
        let is_group = chat_id == GENERAL_CHAT_ID;
        let targets = if is_group {
            self.peers
                .values()
                .filter(|p| p.online)
                .map(|p| p.addr)
                .collect()
        } else {
            self.peers
                .get(chat_id)
                .map(|p| vec![p.addr])
                .unwrap_or_default()
        };
        (is_group, targets)
    }

    fn apply_edit_local_and_send(&mut self, chat_id: String, msg_id: u64, new_text: String) {
        let cleaned = new_text.trim().to_owned();
        if cleaned.is_empty() {
            return;
        }
        let mut changed = false;
        if let Some(list) = self.messages.get_mut(&chat_id) {
            if let Some(m) = list
                .iter_mut()
                .find(|m| m.msg_id == msg_id && m.outgoing)
            {
                if m.text != cleaned {
                    m.text = cleaned.clone();
                    m.edited = true;
                    changed = true;
                }
            }
        }
        if changed {
            self.history_dirty = true;
            let (is_group, targets) = self.chat_targets(&chat_id);
            self.net.send_edit(msg_id, targets, is_group, cleaned);
        }
    }

    fn apply_delete_local_and_send(&mut self, chat_id: String, msg_id: u64) {
        let mut removed = false;
        if let Some(list) = self.messages.get_mut(&chat_id) {
            let before = list.len();
            list.retain(|m| !(m.msg_id == msg_id && m.outgoing));
            removed = list.len() < before;
        }
        if removed {
            self.history_dirty = true;
            let (is_group, targets) = self.chat_targets(&chat_id);
            self.net.send_delete(msg_id, targets, is_group);
        }
    }

    fn toggle_reaction_local_and_send(&mut self, chat_id: String, msg_id: u64, emoji: String) {
        let my_id = self.net.my_id.clone();
        let mut add = true;
        let mut found = false;
        if let Some(list) = self.messages.get_mut(&chat_id) {
            if let Some(m) = list.iter_mut().find(|m| m.msg_id == msg_id) {
                found = true;
                let users = m.reactions.entry(emoji.clone()).or_default();
                if let Some(pos) = users.iter().position(|u| u == &my_id) {
                    users.remove(pos);
                    add = false;
                    if users.is_empty() {
                        m.reactions.remove(&emoji);
                    }
                } else {
                    users.push(my_id);
                    add = true;
                }
            }
        }
        if found {
            self.history_dirty = true;
            let (is_group, targets) = self.chat_targets(&chat_id);
            self.net.send_react(msg_id, targets, is_group, emoji, add);
        }
    }

    fn push_message(&mut self, chat_id: &str, msg: ChatMessage, mark_unread: bool) {
        let list = self.messages.entry(chat_id.to_owned()).or_default();
        if list.iter().any(|m| m.msg_id == msg.msg_id) {
            return;
        }
        list.push_back(msg);
        while list.len() > MAX_MESSAGES_PER_CHAT {
            list.pop_front();
        }
        if mark_unread {
            *self.unread.entry(chat_id.to_owned()).or_insert(0) += 1;
        }
        self.history_dirty = true;
    }

    fn trigger_notification(
        &mut self,
        ctx: &egui::Context,
        chat_id: String,
        title: String,
        text: &str,
        skip_os_notify: bool,
    ) {
        if !self.settings.notifications_enabled {
            return;
        }
        let body = if self.settings.notification_preview {
            truncate_chars(text, 56)
        } else {
            i18n::tr().new_message.clone()
        };
        self.toast = Some(NotificationToast {
            chat_id,
            title: title.clone(),
            body: body.clone(),
            shown_at: Instant::now(),
        });
        if self.settings.os_notifications && !skip_os_notify {
            if let Some(cb) = &self.os_notify_callback {
                cb(&title, &body);
            } else {
                send_os_notification(&title, &body);
            }
        }
        ctx.request_repaint_after(Duration::from_millis(500));
    }

    fn poll_network(&mut self, ctx: &egui::Context) {
        let window_focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));

        while let Ok(event) = self.rx.try_recv() {
            match event {
                NetEvent::PeerSeen {
                    id,
                    name,
                    addr,
                    avatar_hash,
                } => {
                    let existed = self.peers.contains_key(&id);
                    let was_online = self.peers.get(&id).map(|p| p.online).unwrap_or(false);
                    let entry = self.peers.entry(id.clone()).or_insert(Peer {
                        id: id.clone(),
                        name: if name.is_empty() {
                            i18n::tr().default_member.clone()
                        } else {
                            name.clone()
                        },
                        addr,
                        last_seen: Instant::now(),
                        online: true,
                        avatar_hash: None,
                    });
                    if !name.is_empty() && (!existed || entry.name != name) {
                        entry.name = name;
                        self.history_dirty = true;
                    }
                    if (!addr.ip().is_loopback() || entry.addr.ip().is_loopback())
                        && entry.addr != addr
                    {
                        entry.addr = addr;
                        self.history_dirty = true;
                    }
                    entry.last_seen = Instant::now();
                    entry.online = true;
                    let peer_addr = entry.addr;
                    let current_hash = entry.avatar_hash.clone();
                    let has_tex = self.avatar_textures.contains_key(&id);
                    if let Some(ref h) = avatar_hash {
                        if current_hash.as_deref() != Some(h.as_str()) || !has_tex {
                            let should_req = self
                                .avatar_req_at
                                .get(&id)
                                .map(|(rh, t)| {
                                    rh != h || t.elapsed() >= Duration::from_secs(10)
                                })
                                .unwrap_or(true);
                            if should_req {
                                self.avatar_req_at
                                    .insert(id.clone(), (h.clone(), Instant::now()));
                                self.net.request_avatar(peer_addr);
                            }
                        }
                    } else if current_hash.is_some() {
                        if let Some(p) = self.peers.get_mut(&id) {
                            p.avatar_hash = None;
                        }
                        self.avatar_textures.remove(&id);
                        if let Some(dir) = &self.data_dir {
                            let _ = std::fs::remove_file(
                                dir.join("avatars")
                                    .join(format!("{}.png", sanitize_avatar_id(&id))),
                            );
                        }
                        self.history_dirty = true;
                    }
                    if !existed {
                        if let Some(q) = self.messages.get(GENERAL_CHAT_ID) {
                            let batch: Vec<net::SyncItem> = q
                                .iter()
                                .rev()
                                .take(30)
                                .collect::<Vec<_>>()
                                .into_iter()
                                .rev()
                                .map(|m| net::SyncItem {
                                    msg_id: m.msg_id,
                                    from_id: m.sender_id.clone(),
                                    from_name: m.sender_name.clone(),
                                    text: m.text.clone(),
                                    time: m.time.clone(),
                                    edited: m.edited,
                                    reactions: m.reactions.clone(),
                                })
                                .collect();
                            net::send_sync_batch(peer_addr, batch);
                        }
                    }
                    if !existed || !was_online {
                        self.share_online_peers();
                    }
                }
                NetEvent::PeerOffline { id } => {
                    if let Some(peer) = self.peers.get_mut(&id) {
                        peer.online = false;
                    }
                }
                NetEvent::MessageReceived {
                    msg_id,
                    from_id,
                    from_name,
                    from_ip,
                    from_port,
                    is_group,
                    text,
                    reply_to,
                    bg_notified,
                } => {
                    let effective_port = if from_port != 0 {
                        from_port
                    } else {
                        net::DISCOVERY_PORT
                    };
                    let existed = self.peers.contains_key(&from_id);
                    let entry = self.peers.entry(from_id.clone()).or_insert(Peer {
                        id: from_id.clone(),
                        name: from_name.clone(),
                        addr: SocketAddr::new(from_ip, effective_port),
                        last_seen: Instant::now(),
                        online: true,
                        avatar_hash: None,
                    });
                    if !existed || entry.name != from_name {
                        entry.name = from_name.clone();
                        self.history_dirty = true;
                    }
                    if from_port != 0 {
                        let new_addr = SocketAddr::new(from_ip, from_port);
                        if entry.addr != new_addr {
                            entry.addr = new_addr;
                            self.history_dirty = true;
                        }
                    }
                    entry.last_seen = Instant::now();
                    entry.online = true;

                    let chat_id = if is_group {
                        GENERAL_CHAT_ID.to_owned()
                    } else {
                        from_id.clone()
                    };
                    let viewing_this = !self.show_settings
                        && self.selected_chat == chat_id
                        && (!self.last_is_mobile || self.mobile_in_chat);

                    self.push_message(
                        &chat_id,
                        ChatMessage {
                            msg_id,
                            sender_id: from_id,
                            sender_name: from_name.clone(),
                            text: text.clone(),
                            time: now_hhmm(),
                            outgoing: false,
                            failed: false,
                            delivered: true,
                            edited: false,
                            reactions: HashMap::new(),
                            reply_to,
                            media: None,
                            created_at: Instant::now(),
                        },
                        !viewing_this,
                    );

                    if !viewing_this || !window_focused {
                        let title = if is_group {
                            i18n::fmt1(&i18n::tr().general_chat_sender_fmt, &from_name)
                        } else {
                            from_name
                        };
                        self.trigger_notification(ctx, chat_id, title, &text, bg_notified);
                    }
                }
                NetEvent::MediaReceived {
                    msg_id,
                    from_id,
                    from_name,
                    from_ip,
                    from_port,
                    is_group,
                    kind,
                    filename,
                    caption,
                    bytes,
                    reply_to,
                    bg_notified,
                } => {
                    let effective_port = if from_port != 0 {
                        from_port
                    } else {
                        net::DISCOVERY_PORT
                    };
                    let existed = self.peers.contains_key(&from_id);
                    let entry = self.peers.entry(from_id.clone()).or_insert(Peer {
                        id: from_id.clone(),
                        name: from_name.clone(),
                        addr: SocketAddr::new(from_ip, effective_port),
                        last_seen: Instant::now(),
                        online: true,
                        avatar_hash: None,
                    });
                    if !existed || entry.name != from_name {
                        entry.name = from_name.clone();
                        self.history_dirty = true;
                    }
                    entry.last_seen = Instant::now();
                    entry.online = true;

                    let size_bytes = bytes.len() as u64;
                    let local_file =
                        media::save_media_file(&self.data_dir, msg_id, &filename, &bytes);
                    let attachment = local_file.map(|lf| MediaAttachment {
                        kind: kind.clone(),
                        filename: filename.clone(),
                        local_file: lf,
                        size_bytes,
                    });

                    let chat_id = if is_group {
                        GENERAL_CHAT_ID.to_owned()
                    } else {
                        from_id.clone()
                    };
                    let viewing_this = !self.show_settings
                        && self.selected_chat == chat_id
                        && (!self.last_is_mobile || self.mobile_in_chat);

                    self.push_message(
                        &chat_id,
                        ChatMessage {
                            msg_id,
                            sender_id: from_id,
                            sender_name: from_name.clone(),
                            text: caption.clone(),
                            time: now_hhmm(),
                            outgoing: false,
                            failed: false,
                            delivered: true,
                            edited: false,
                            reactions: HashMap::new(),
                            reply_to,
                            media: attachment,
                            created_at: Instant::now(),
                        },
                        !viewing_this,
                    );

                    if !viewing_this || !window_focused {
                        let s = i18n::tr();
                        let title = if is_group {
                            i18n::fmt1(&s.general_chat_sender_fmt, &from_name)
                        } else {
                            from_name
                        };
                        let preview = if !caption.trim().is_empty() {
                            caption
                        } else {
                            match kind.as_str() {
                                "video" => i18n::fmt1(&s.media_video_fmt, &filename),
                                "gif" => s.media_gif.clone(),
                                "file" => format!("{}: {}", s.media_file, filename),
                                _ => s.media_photo.clone(),
                            }
                        };
                        self.trigger_notification(ctx, chat_id, title, &preview, bg_notified);
                    }
                }
                NetEvent::MessageDelivered { chat_id, msg_id } => {
                    if let Some(list) = self.messages.get_mut(&chat_id) {
                        if let Some(m) = list.iter_mut().rev().find(|m| m.msg_id == msg_id) {
                            m.delivered = true;
                            m.failed = false;
                            self.history_dirty = true;
                        }
                    }
                }
                NetEvent::SendFailed { chat_id, msg_id } => {
                    if let Some(list) = self.messages.get_mut(&chat_id) {
                        if let Some(m) = list.iter_mut().rev().find(|m| m.msg_id == msg_id) {
                            m.failed = true;
                            self.history_dirty = true;
                        }
                    }
                }
                NetEvent::StatusNotice { text, is_error } => {
                    self.status_notice = Some((text, is_error, Instant::now()));
                }
                NetEvent::SyncMessages { messages } => {
                    let mut added = 0usize;
                    for item in messages {
                        let outgoing = item.from_id == self.net.my_id;
                        let before = self.messages.get(GENERAL_CHAT_ID).map(|q| q.len()).unwrap_or(0);
                        self.push_message(
                            GENERAL_CHAT_ID,
                            ChatMessage {
                                msg_id: item.msg_id,
                                sender_id: item.from_id,
                                sender_name: item.from_name,
                                text: item.text,
                                time: item.time,
                                outgoing,
                                failed: false,
                                delivered: true,
                                edited: item.edited,
                                reactions: item.reactions,
                                reply_to: None,
                                media: None,
                                created_at: Instant::now()
                                    .checked_sub(Duration::from_secs(10))
                                    .unwrap_or_else(Instant::now),
                            },
                            false,
                        );
                        let after = self.messages.get(GENERAL_CHAT_ID).map(|q| q.len()).unwrap_or(0);
                        if after > before {
                            added += 1;
                        }
                    }
                    if added > 0 {
                        self.save_history();
                    }
                }
                NetEvent::MessageEdited {
                    msg_id,
                    from_id,
                    is_group,
                    new_text,
                } => {
                    let chat_id = if is_group {
                        GENERAL_CHAT_ID.to_owned()
                    } else {
                        from_id.clone()
                    };
                    if let Some(list) = self.messages.get_mut(&chat_id) {
                        if let Some(m) = list
                            .iter_mut()
                            .find(|m| m.msg_id == msg_id && m.sender_id == from_id)
                        {
                            m.text = new_text;
                            m.edited = true;
                            self.history_dirty = true;
                        }
                    }
                }
                NetEvent::MessageDeleted {
                    msg_id,
                    from_id,
                    is_group,
                } => {
                    let chat_id = if is_group {
                        GENERAL_CHAT_ID.to_owned()
                    } else {
                        from_id.clone()
                    };
                    if let Some(list) = self.messages.get_mut(&chat_id) {
                        let before = list.len();
                        list.retain(|m| !(m.msg_id == msg_id && m.sender_id == from_id));
                        if list.len() < before {
                            self.history_dirty = true;
                        }
                    }
                }
                NetEvent::MessageReacted {
                    msg_id,
                    from_id,
                    is_group,
                    emoji,
                    add,
                } => {
                    let chat_id = if is_group {
                        GENERAL_CHAT_ID.to_owned()
                    } else {
                        from_id.clone()
                    };
                    if let Some(list) = self.messages.get_mut(&chat_id) {
                        if let Some(m) = list.iter_mut().find(|m| m.msg_id == msg_id) {
                            if add {
                                let users = m.reactions.entry(emoji).or_default();
                                if !users.contains(&from_id) {
                                    users.push(from_id);
                                }
                            } else if let Some(users) = m.reactions.get_mut(&emoji) {
                                users.retain(|u| u != &from_id);
                                if users.is_empty() {
                                    m.reactions.remove(&emoji);
                                }
                            }
                            self.history_dirty = true;
                        }
                    }
                }
                NetEvent::PeerListReceived { from_id: _, peers } => {
                    let now = Instant::now();
                    for p in peers {
                        if p.id == self.net.my_id || p.tcp_port == 0 {
                            continue;
                        }
                        let Ok(ip) = p.ip.parse::<std::net::IpAddr>() else {
                            continue;
                        };
                        let addr = SocketAddr::new(ip, p.tcp_port);
                        let is_online = self.peers.get(&p.id).map(|e| e.online).unwrap_or(false);
                        let recently_probed = self
                            .last_probe
                            .get(&addr)
                            .map(|t| now.duration_since(*t) < Duration::from_secs(5))
                            .unwrap_or(false);
                        if !is_online && !recently_probed {
                            self.last_probe.insert(addr, now);
                            self.net.probe_peer(addr);
                        }
                    }
                }
                NetEvent::AvatarReceived {
                    peer_id,
                    hash,
                    png_bytes,
                } => {
                    if let Some(tex) = load_circular_avatar_texture(
                        ctx,
                        &format!("avatar_{}", peer_id),
                        &png_bytes,
                    ) {
                        self.avatar_textures.insert(peer_id.clone(), tex);
                        if let Some(dir) = &self.data_dir {
                            let av_dir = dir.join("avatars");
                            let _ = std::fs::create_dir_all(&av_dir);
                            let _ = std::fs::write(
                                av_dir.join(format!("{}.png", sanitize_avatar_id(&peer_id))),
                                &png_bytes,
                            );
                        }
                        if let Some(peer) = self.peers.get_mut(&peer_id) {
                            peer.avatar_hash = Some(hash);
                        }
                        self.history_dirty = true;
                    }
                }
                NetEvent::Tick => {
                    let now = Instant::now();
                    let mut to_probe = Vec::new();
                    for peer in self.peers.values_mut() {
                        if peer.online {
                            let age = now.duration_since(peer.last_seen);
                            if age > PEER_TIMEOUT {
                                peer.online = false;
                            } else if age > Duration::from_secs(4) {
                                to_probe.push(peer.addr);
                            }
                        }
                    }
                    for addr in to_probe {
                        let recently_probed = self
                            .last_probe
                            .get(&addr)
                            .map(|t| now.duration_since(*t) < Duration::from_secs(3))
                            .unwrap_or(false);
                        if !recently_probed {
                            self.last_probe.insert(addr, now);
                            self.net.probe_peer(addr);
                        }
                    }
                    let should_gossip = self
                        .last_gossip
                        .map(|t| now.duration_since(t) >= Duration::from_secs(6))
                        .unwrap_or(true);
                    if should_gossip {
                        self.share_online_peers();
                    }
                }
            }
        }

        if let Some((_, _, at)) = &self.status_notice {
            if at.elapsed() > Duration::from_secs(4) {
                self.status_notice = None;
            }
        }

        if let Some(toast) = &self.toast {
            if toast.shown_at.elapsed() >= TOAST_DURATION {
                self.toast = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(500));
            }
        }
    }

    fn send_current_draft(&mut self, is_mobile: bool) {
        let text = self.draft.trim().to_owned();
        if text.is_empty() {
            return;
        }
        self.draft.clear();

        let chat_id = self.selected_chat.clone();
        let is_group = chat_id == GENERAL_CHAT_ID;
        let targets: Vec<SocketAddr> = if is_group {
            self.peers
                .values()
                .filter(|p| p.online)
                .map(|p| p.addr)
                .collect()
        } else {
            self.peers
                .get(&chat_id)
                .map(|p| vec![p.addr])
                .unwrap_or_default()
        };

        let msg_id = self.net.next_msg_id();
        let failed = !is_group && targets.is_empty();

        let reply_to = self
            .replying_to
            .as_ref()
            .filter(|(cid, _)| cid == &chat_id)
            .map(|(_, r)| r.clone());
        if reply_to.is_some() {
            self.replying_to = None;
        }
        self.drafts.remove(&chat_id);

        self.push_message(
            &chat_id,
            ChatMessage {
                msg_id,
                sender_id: self.net.my_id.clone(),
                sender_name: self.settings.device_name.clone(),
                text: text.clone(),
                time: now_hhmm(),
                outgoing: true,
                failed,
                delivered: false,
                edited: false,
                reactions: HashMap::new(),
                reply_to: reply_to.clone(),
                media: None,
                created_at: Instant::now(),
            },
            false,
        );

        if !targets.is_empty() {
            self.net
                .send_chat(chat_id, msg_id, targets, is_group, text, reply_to);
        }
        if !is_mobile {
            self.focus_input = true;
        }
    }

    fn save_name(&mut self) {
        let cleaned = self.name_draft.trim().chars().take(32).collect::<String>();
        if !cleaned.is_empty() {
            self.settings.device_name = cleaned.clone();
            self.net.set_name(cleaned);
            self.settings.save(&self.settings_path);
            self.status_notice =
                Some((i18n::tr().device_name_saved.clone(), false, Instant::now()));
        }
        self.name_draft = self.settings.device_name.clone();
    }

    fn sorted_peers(&self) -> Vec<(String, String, bool)> {
        let mut peers: Vec<(String, String, bool)> = self
            .peers
            .values()
            .map(|p| (p.id.clone(), p.name.clone(), p.online))
            .collect();
        peers.sort_by(|a, b| {
            b.2.cmp(&a.2)
                .then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase()))
        });
        peers
    }

    fn handle_back_gesture(&mut self, ctx: &egui::Context, is_mobile: bool, _pal: Palette, actions: &mut UiActions) {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.media_viewer.is_some() {
                self.media_viewer = None;
                return;
            }
            if self.show_msg_search {
                self.show_msg_search = false;
                self.msg_search.clear();
                self.hide_native_ime();
                return;
            }
            if self.show_emoji_picker {
                self.show_emoji_picker = false;
                return;
            }
            if self.show_attach_panel {
                self.show_attach_panel = false;
                return;
            }
            if self.msg_action_target.is_some() {
                self.msg_action_target = None;
                return;
            }
            if self.editing_msg.is_some() {
                self.editing_msg = None;
                self.edit_draft.clear();
                self.show_soft_kb = false;
                self.hide_native_ime();
                return;
            }
            if self.show_settings || (is_mobile && self.mobile_in_chat) {
                actions.go_back = true;
                return;
            }
            if is_mobile {
                self.show_soft_kb = false;
                self.hide_native_ime();
                if let Some(ime) = &self.native_ime {
                    ime.move_to_background();
                }
                return;
            }
        }

        if !is_mobile || (!self.show_settings && !self.mobile_in_chat) {
            return;
        }

        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            actions.go_back = true;
        }
    }

    fn render_sidebar_content(
        &mut self,
        ui: &mut egui::Ui,
        pal: Palette,
        is_mobile: bool,
        sorted_peers: &[(String, String, bool)],
        online_count: usize,
        actions: &mut UiActions,
    ) {
        egui::Frame::none()
            .fill(pal.bg_panel)
            .inner_margin(egui::Margin::symmetric(12.0, 10.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(
                            egui::RichText::new("LANgram")
                                .size(if is_mobile { 21.0 } else { 18.0 })
                                .strong()
                                .color(pal.accent),
                        );
                        ui.label(
                            egui::RichText::new(&self.settings.device_name)
                                .size(12.0)
                                .color(pal.text_muted),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let active = self.show_settings;
                        let btn_bg = if active { pal.accent } else { pal.bg_input };
                        let btn_fg = if active {
                            egui::Color32::WHITE
                        } else {
                            pal.text
                        };
                        let s = i18n::tr();
                        let btn_h = if is_mobile { 34.0 } else { 28.0 };
                        if ui
                            .add_sized(
                                [98.0, btn_h],
                                egui::Button::new(
                                    egui::RichText::new(&s.settings).size(12.5).color(btn_fg),
                                )
                                .fill(btn_bg)
                                .rounding(egui::Rounding::same(8.0)),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            actions.open_settings = true;
                        }
                    });
                });
            });

        paint_divider(ui, pal.divider);

        egui::TopBottomPanel::bottom("sidebar_footer")
            .frame(
                egui::Frame::none()
                    .fill(pal.bg_panel)
                    .inner_margin(egui::Margin::symmetric(10.0, 8.0)),
            )
            .show_inside(ui, |ui| {
                ui.horizontal(|ui| {
                    let btn_sz = if is_mobile { 34.0 } else { 26.0 };
                    let w = (ui.available_width() - btn_sz - 10.0).max(90.0);
                    let s = i18n::tr();
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.manual_addr)
                            .desired_width(w)
                            .hint_text(&s.manual_addr_hint),
                    );
                    if is_mobile && (resp.clicked() || resp.gained_focus()) {
                        actions.request_system_ime = Some(NativeImeTarget::ManualAddr);
                    }
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        actions.do_connect = true;
                    }
                    if ui
                        .add_sized(
                            [btn_sz, btn_sz],
                            egui::Button::new(
                                egui::RichText::new("+").size(16.0).color(egui::Color32::WHITE),
                            )
                            .fill(pal.accent)
                            .rounding(egui::Rounding::same(7.0)),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        actions.do_connect = true;
                    }
                });

                if let Some((text, is_err, _)) = &self.status_notice {
                    let col = if *is_err { pal.danger } else { pal.online };
                    ui.label(egui::RichText::new(text).size(11.5).color(col));
                }

                ui.add_space(4.0);
                let s = i18n::tr();
                let addr_str = self.net.display_addr();
                if ui
                    .add(
                        egui::Label::new(
                            egui::RichText::new(i18n::fmt1(&s.my_address_fmt, &addr_str))
                                .size(11.5)
                                .color(pal.text_muted),
                        )
                        .sense(egui::Sense::click()),
                    )
                    .on_hover_text(&s.click_to_copy)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    actions.copy_text = Some(addr_str);
                }
            });

        let show_upd_banner = !self.update_banner_dismissed
            && matches!(
                self.update_state,
                UpdateState::Available { .. } | UpdateState::Downloading { .. }
            );
        if show_upd_banner {
            egui::Frame::none()
                .fill(mix(pal.bg_panel, pal.accent, 0.22))
                .inner_margin(egui::Margin::symmetric(10.0, 7.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let s = i18n::tr();
                        match &self.update_state {
                            UpdateState::Available { version, .. } => {
                                ui.label(
                                    egui::RichText::new(i18n::fmt1(
                                        &s.update_available_short_fmt,
                                        version,
                                    ))
                                    .size(12.5)
                                    .strong()
                                    .color(pal.text),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new("×")
                                                        .size(14.0)
                                                        .color(pal.text_muted),
                                                )
                                                .frame(false),
                                            )
                                            .clicked()
                                        {
                                            actions.dismiss_update_banner = true;
                                        }
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new(&s.update_btn)
                                                        .size(12.0)
                                                        .color(egui::Color32::WHITE),
                                                )
                                                .fill(pal.accent)
                                                .rounding(egui::Rounding::same(7.0)),
                                            )
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            actions.install_update = true;
                                        }
                                    },
                                );
                            }
                            UpdateState::Downloading { version, progress } => {
                                let label = if *progress > 0 {
                                    i18n::fmt2(&s.downloading_pct_fmt, version, progress)
                                } else {
                                    i18n::fmt1(&s.downloading_fmt, version)
                                };
                                ui.label(
                                    egui::RichText::new(label)
                                        .size(12.5)
                                        .strong()
                                        .color(pal.accent),
                                );
                            }
                            _ => {}
                        }
                    });
                });
        }

        egui::Frame::none()
            .fill(pal.bg_panel)
            .inner_margin(egui::Margin::symmetric(10.0, 6.0))
            .show(ui, |ui| {
                egui::Frame::none()
                    .fill(pal.bg_input)
                    .rounding(egui::Rounding::same(10.0))
                    .inner_margin(egui::Margin::symmetric(8.0, 2.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let w = (ui.available_width()
                                - if self.chat_search.is_empty() { 4.0 } else { 24.0 })
                                .max(60.0);
                            let resp = ui.add(
                                egui::TextEdit::singleline(&mut self.chat_search)
                                    .frame(false)
                                    .margin(egui::vec2(2.0, 5.0))
                                    .desired_width(w)
                                    .hint_text(
                                        egui::RichText::new(&i18n::tr().search_chats_hint)
                                            .size(12.5)
                                            .color(pal.text_muted),
                                    ),
                            );
                            if is_mobile
                                && (resp.clicked() || (resp.gained_focus() && !self.ime_open))
                            {
                                actions.request_system_ime = Some(NativeImeTarget::ChatSearch);
                            }
                            if !self.chat_search.is_empty()
                                && ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("×")
                                                .size(14.0)
                                                .color(pal.text_muted),
                                        )
                                        .frame(false),
                                    )
                                    .clicked()
                            {
                                self.chat_search.clear();
                            }
                        });
                    });
            });

        let query = self.chat_search.trim().to_lowercase();

        egui::ScrollArea::vertical()
            .id_source("chat_list_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let s = i18n::tr();
                let gen_last = self.messages.get(GENERAL_CHAT_ID).and_then(|q| q.back());
                let gen_draft = self
                    .drafts
                    .get(GENERAL_CHAT_ID)
                    .filter(|d| !d.trim().is_empty());
                let gen_preview = if let Some(d) = gen_draft {
                    i18n::fmt1(&s.draft_prefix_fmt, truncate_chars(d, 20))
                } else {
                    gen_last
                        .map(|m| {
                            let body = if !m.text.is_empty() {
                                m.text.clone()
                            } else if let Some(att) = &m.media {
                                match att.kind.as_str() {
                                    "video" => s.media_video.clone(),
                                    "gif" => "GIF".to_owned(),
                                    "file" => s.media_file.clone(),
                                    _ => s.media_photo_short.clone(),
                                }
                            } else {
                                String::new()
                            };
                            truncate_chars(&format!("{}: {}", m.sender_name, body), 28)
                        })
                        .unwrap_or_else(|| i18n::fmt1(&s.online_count_sidebar_fmt, online_count))
                };
                let gen_time = gen_last.map(|m| m.time.as_str()).unwrap_or("");
                let gen_unread = self.unread.get(GENERAL_CHAT_ID).copied().unwrap_or(0);
                let gen_selected = !is_mobile
                    && !self.show_settings
                    && self.selected_chat == GENERAL_CHAT_ID;

                let mut shown_any = false;
                let gen_title_lower = s.general_chat.to_lowercase();
                if query.is_empty() || gen_title_lower.contains(&query) {
                    shown_any = true;
                    if draw_chat_row(
                        ui,
                        pal,
                        is_mobile,
                        &s.general_chat,
                        &gen_preview,
                        gen_time,
                        "#",
                        pal.accent,
                        online_count > 0,
                        gen_selected,
                        gen_unread,
                        None,
                    ) {
                        actions.select_chat = Some(GENERAL_CHAT_ID.to_owned());
                    }
                }

                if sorted_peers.is_empty() {
                    ui.add_space(24.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new(&s.searching_devices)
                                .size(13.5)
                                .strong()
                                .color(pal.text_muted),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(&s.open_on_second_device)
                                .size(12.0)
                                .color(pal.text_muted),
                        );
                    });
                } else {
                    for (peer_id, peer_name, online) in sorted_peers {
                        if !query.is_empty() && !peer_name.to_lowercase().contains(&query) {
                            continue;
                        }
                        shown_any = true;
                        let last = self.messages.get(peer_id).and_then(|q| q.back());
                        let peer_draft = self
                            .drafts
                            .get(peer_id)
                            .filter(|d| !d.trim().is_empty());
                        let preview = if let Some(d) = peer_draft {
                            i18n::fmt1(&s.draft_prefix_fmt, truncate_chars(d, 20))
                        } else {
                            last.map(|m| {
                                if !m.text.is_empty() {
                                    truncate_chars(&m.text, 28)
                                } else if let Some(att) = &m.media {
                                    match att.kind.as_str() {
                                        "video" => i18n::fmt1(
                                            &s.media_video_fmt,
                                            truncate_chars(&att.filename, 18),
                                        ),
                                        "gif" => s.media_gif.clone(),
                                        "file" => format!(
                                            "{}: {}",
                                            s.media_file,
                                            truncate_chars(&att.filename, 18)
                                        ),
                                        _ => s.media_photo.clone(),
                                    }
                                } else {
                                    String::new()
                                }
                            })
                            .unwrap_or_else(|| {
                                if *online {
                                    s.status_online.clone()
                                } else {
                                    s.status_offline.clone()
                                }
                            })
                        };
                        let time = last.map(|m| m.time.as_str()).unwrap_or("");
                        let unread = self.unread.get(peer_id).copied().unwrap_or(0);
                        let initial = first_initial(peer_name);
                        let selected =
                            !is_mobile && !self.show_settings && self.selected_chat == *peer_id;
                        let peer_tex = self.avatar_textures.get(peer_id).map(|t| t.id());
                        if draw_chat_row(
                            ui,
                            pal,
                            is_mobile,
                            peer_name,
                            &preview,
                            time,
                            &initial,
                            avatar_color(peer_id),
                            *online,
                            selected,
                            unread,
                            peer_tex,
                        ) {
                            actions.select_chat = Some(peer_id.clone());
                        }
                    }
                    if !shown_any && !query.is_empty() {
                        ui.add_space(24.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new(&s.no_chats_found)
                                    .size(13.0)
                                    .color(pal.text_muted),
                            );
                        });
                    }
                }
            });
    }

    fn render_chat_content(
        &mut self,
        ui: &mut egui::Ui,
        pal: Palette,
        is_mobile: bool,
        online_count: usize,
        actions: &mut UiActions,
    ) {
        let s = i18n::tr();
        let is_group = self.selected_chat == GENERAL_CHAT_ID;
        let (header_title, header_sub, header_color, header_initial, is_online) = if is_group {
            (
                s.general_chat.clone(),
                i18n::fmt1(&s.online_count_header_fmt, online_count),
                pal.accent,
                "#".to_owned(),
                online_count > 0,
            )
        } else if let Some(p) = self.peers.get(&self.selected_chat) {
            (
                p.name.clone(),
                if p.online {
                    s.status_online.clone()
                } else {
                    s.status_offline.clone()
                },
                avatar_color(&p.id),
                first_initial(&p.name),
                p.online,
            )
        } else {
            (
                s.chat_fallback_title.clone(),
                "".to_owned(),
                pal.accent,
                "?".to_owned(),
                false,
            )
        };

        let other_unread: usize = self
            .unread
            .iter()
            .filter(|(id, _)| **id != self.selected_chat)
            .map(|(_, c)| *c)
            .sum();

        egui::TopBottomPanel::top("chat_header")
            .frame(
                egui::Frame::none()
                    .fill(pal.bg_panel)
                    .inner_margin(egui::Margin::symmetric(12.0, 9.0)),
            )
            .show_inside(ui, |ui| {
                ui.horizontal(|ui| {
                    if is_mobile {
                        let back_label = if other_unread > 0 {
                            format!("← {}", other_unread)
                        } else {
                            "←".to_owned()
                        };
                        if ui
                            .add_sized(
                                [if other_unread > 0 { 52.0 } else { 38.0 }, 36.0],
                                egui::Button::new(
                                    egui::RichText::new(back_label)
                                        .size(16.0)
                                        .strong()
                                        .color(pal.accent),
                                )
                                .fill(pal.bg_input)
                                .rounding(egui::Rounding::same(8.0)),
                            )
                            .clicked()
                        {
                            actions.go_back = true;
                        }
                        ui.add_space(4.0);
                    }

                    let header_tex = if is_group {
                        None
                    } else {
                        self.avatar_textures.get(&self.selected_chat).map(|t| t.id())
                    };
                    let (av_rect, _) =
                        ui.allocate_exact_size(egui::vec2(36.0, 36.0), egui::Sense::hover());
                    paint_avatar(
                        ui.painter(),
                        av_rect.center(),
                        18.0,
                        header_color,
                        &header_initial,
                        is_online,
                        pal,
                        header_tex,
                    );
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(
                            egui::RichText::new(&header_title)
                                .size(15.0)
                                .strong()
                                .color(pal.text),
                        );
                        let sub_col = if is_online { pal.accent } else { pal.text_muted };
                        ui.label(egui::RichText::new(&header_sub).size(12.0).color(sub_col));
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if is_mobile {
                            if ui
                                .add_sized(
                                    [36.0, 36.0],
                                    egui::Button::new(
                                        egui::RichText::new("•••")
                                            .size(13.0)
                                            .strong()
                                            .color(pal.text_muted),
                                    )
                                    .fill(pal.bg_input)
                                    .rounding(egui::Rounding::same(8.0)),
                                )
                                .clicked()
                            {
                                actions.open_settings = true;
                            }
                            let ru_open = self.show_soft_kb && self.kb_target == KbTarget::Chat;
                            if ui
                                .add_sized(
                                    [36.0, 36.0],
                                    egui::Button::new(
                                        egui::RichText::new("RU")
                                            .size(12.0)
                                            .strong()
                                            .color(if ru_open {
                                                egui::Color32::WHITE
                                            } else {
                                                pal.text_muted
                                            }),
                                    )
                                    .fill(if ru_open { pal.accent } else { pal.bg_input })
                                    .rounding(egui::Rounding::same(8.0)),
                                )
                                .on_hover_text(&s.fallback_kb_tooltip)
                                .clicked()
                            {
                                actions.toggle_kb = Some(KbTarget::Chat);
                            }
                        }
                        let search_sz = if is_mobile { 36.0 } else { 30.0 };
                        if ui
                            .add_sized(
                                [if is_mobile { 54.0 } else { 60.0 }, search_sz],
                                egui::Button::new(
                                    egui::RichText::new(&s.search_btn)
                                        .size(11.0)
                                        .color(if self.show_msg_search {
                                            egui::Color32::WHITE
                                        } else {
                                            pal.text_muted
                                        }),
                                )
                                .fill(if self.show_msg_search {
                                    pal.accent
                                } else {
                                    pal.bg_input
                                })
                                .rounding(egui::Rounding::same(8.0)),
                            )
                            .on_hover_text(&s.search_in_chat_tooltip)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            actions.toggle_msg_search = true;
                        }
                    });
                });
                if self.show_msg_search {
                    ui.add_space(6.0);
                    egui::Frame::none()
                        .fill(pal.bg_input)
                        .rounding(egui::Rounding::same(9.0))
                        .inner_margin(egui::Margin::symmetric(8.0, 2.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let w = (ui.available_width() - 24.0).max(80.0);
                                let resp = ui.add(
                                    egui::TextEdit::singleline(&mut self.msg_search)
                                        .frame(false)
                                        .margin(egui::vec2(2.0, 5.0))
                                        .desired_width(w)
                                        .hint_text(
                                            egui::RichText::new(&s.search_messages_hint)
                                                .size(12.5)
                                                .color(pal.text_muted),
                                        ),
                                );
                                let mut auto_open_ime = false;
                                if self.focus_msg_search {
                                    resp.request_focus();
                                    self.focus_msg_search = false;
                                    auto_open_ime = true;
                                }
                                if is_mobile
                                    && (auto_open_ime
                                        || resp.clicked()
                                        || (resp.gained_focus() && !self.ime_open))
                                {
                                    self.show_emoji_picker = false;
                                    self.show_attach_panel = false;
                                    actions.hide_kb = true;
                                    actions.request_system_ime = Some(NativeImeTarget::MsgSearch);
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("×")
                                                .size(14.0)
                                                .color(pal.text_muted),
                                        )
                                        .frame(false),
                                    )
                                    .clicked()
                                {
                                    actions.toggle_msg_search = true;
                                }
                            });
                        });
                }
            });

        let kb_open_chat = self.show_soft_kb && self.kb_target == KbTarget::Chat;
        egui::TopBottomPanel::bottom("chat_input")
            .frame(
                egui::Frame::none()
                    .fill(pal.bg_panel)
                    .inner_margin(egui::Margin::symmetric(8.0, 8.0)),
            )
            .show_inside(ui, |ui| {
                if let Some((chat_id, reply)) = &self.replying_to {
                    if chat_id == &self.selected_chat {
                        ui.horizontal(|ui| {
                            let (bar_r, _) = ui.allocate_exact_size(
                                egui::vec2(3.0, 26.0),
                                egui::Sense::hover(),
                            );
                            ui.painter().rect_filled(
                                bar_r,
                                egui::Rounding::same(1.5),
                                pal.accent,
                            );
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                ui.label(
                                    egui::RichText::new(i18n::fmt1(
                                        &s.reply_header_fmt,
                                        &reply.sender_name,
                                    ))
                                    .size(11.0)
                                    .strong()
                                    .color(pal.accent),
                                );
                                ui.label(
                                    egui::RichText::new(truncate_chars(&reply.preview, 44))
                                        .size(11.5)
                                        .color(pal.text_muted),
                                );
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new("×")
                                                    .size(15.0)
                                                    .color(pal.text_muted),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        actions.cancel_reply = true;
                                    }
                                },
                            );
                        });
                        ui.add_space(4.0);
                    }
                }
                if let Some((chat_id, _)) = &self.editing_msg {
                    if chat_id == &self.selected_chat {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(&s.editing_message)
                                    .size(11.5)
                                    .strong()
                                    .color(pal.accent),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new("×")
                                                    .size(14.0)
                                                    .color(pal.text_muted),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        actions.cancel_edit_msg = true;
                                    }
                                },
                            );
                        });
                        ui.add_space(4.0);
                    }
                }
                ui.horizontal(|ui| {
                    let btn_d = if is_mobile { 40.0 } else { 36.0 };
                    let kb_rect_size = egui::vec2(36.0, btn_d);
                    let (kb_rect, kb_resp) =
                        ui.allocate_exact_size(kb_rect_size, egui::Sense::click());
                    let kb_fill = if kb_open_chat {
                        pal.accent
                    } else {
                        pal.bg_input
                    };
                    let kb_fg = if kb_open_chat {
                        egui::Color32::WHITE
                    } else {
                        pal.text_muted
                    };
                    ui.painter()
                        .rect_filled(kb_rect, egui::Rounding::same(10.0), kb_fill);
                    paint_kb_icon(ui.painter(), kb_rect.center(), kb_fg);
                    if kb_resp
                        .on_hover_text(&s.open_sys_kb_tooltip)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        actions.hide_kb = true;
                        let target = if self.editing_msg.is_some() {
                            NativeImeTarget::Edit
                        } else {
                            NativeImeTarget::Chat
                        };
                        actions.request_system_ime = Some(target);
                    }

                    ui.add_space(4.0);
                    let emoji_btn_d = if is_mobile { 36.0 } else { 32.0 };
                    let (em_rect, em_resp) = ui.allocate_exact_size(
                        egui::vec2(emoji_btn_d, emoji_btn_d),
                        egui::Sense::click(),
                    );
                    let em_bg = if self.show_emoji_picker {
                        pal.accent
                    } else {
                        pal.bg_input
                    };
                    ui.painter()
                        .rect_filled(em_rect, egui::Rounding::same(10.0), em_bg);
                    if let Some(tid) = self.emoji_atlas.texture_for(ui.ctx(), "😊") {
                        let icon_r = egui::Rect::from_center_size(
                            em_rect.center(),
                            egui::vec2(20.0, 20.0),
                        );
                        ui.painter().image(
                            tid,
                            icon_r,
                            egui::Rect::from_min_max(
                                egui::pos2(0.0, 0.0),
                                egui::pos2(1.0, 1.0),
                            ),
                            egui::Color32::WHITE,
                        );
                    } else {
                        ui.painter().text(
                            em_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            ":)",
                            egui::FontId::proportional(14.0),
                            pal.text_muted,
                        );
                    }
                    if em_resp
                        .on_hover_text(&s.emoji_tooltip)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        actions.toggle_emoji_picker = true;
                    }

                    ui.add_space(4.0);
                    let attach_d = if is_mobile { 36.0 } else { 32.0 };
                    let (at_rect, at_resp) = ui.allocate_exact_size(
                        egui::vec2(attach_d, attach_d),
                        egui::Sense::click(),
                    );
                    let at_bg = if self.show_attach_panel {
                        pal.accent
                    } else if at_resp.hovered() {
                        pal.bg_hover
                    } else {
                        pal.bg_input
                    };
                    ui.painter()
                        .rect_filled(at_rect, egui::Rounding::same(10.0), at_bg);
                    ui.painter().text(
                        at_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "+",
                        egui::FontId::proportional(20.0),
                        if self.show_attach_panel {
                            egui::Color32::WHITE
                        } else {
                            pal.accent
                        },
                    );
                    if at_resp
                        .on_hover_text(&s.attach_tooltip)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        actions.toggle_attach_panel = true;
                    }

                    ui.add_space(4.0);
                    let pill_w = (ui.available_width() - btn_d - 10.0).max(80.0);
                    let is_editing_here = self
                        .editing_msg
                        .as_ref()
                        .map(|(cid, _)| cid == &self.selected_chat)
                        .unwrap_or(false);
                    egui::Frame::none()
                        .fill(pal.bg_input)
                        .rounding(egui::Rounding::same(19.0))
                        .inner_margin(egui::Margin::symmetric(
                            12.0,
                            if is_mobile { 10.0 } else { 8.0 },
                        ))
                        .show(ui, |ui| {
                            let buf = if is_editing_here {
                                &mut self.edit_draft
                            } else {
                                &mut self.draft
                            };
                            let hint = if is_editing_here {
                                s.edit_message_hint.as_str()
                            } else {
                                s.write_message_hint.as_str()
                            };
                            let resp = ui.add(
                                egui::TextEdit::singleline(buf)
                                    .frame(false)
                                    .desired_width((pill_w - 24.0).max(40.0))
                                    .hint_text(egui::RichText::new(hint).color(pal.text_muted)),
                            );
                            if is_mobile
                                && !kb_open_chat
                                && (resp.clicked() || resp.gained_focus())
                            {
                                self.show_emoji_picker = false;
                                self.show_attach_panel = false;
                                actions.request_system_ime = Some(if is_editing_here {
                                    NativeImeTarget::Edit
                                } else {
                                    NativeImeTarget::Chat
                                });
                            }
                            if !is_mobile
                                && (self.show_emoji_picker || self.show_attach_panel)
                                && resp.clicked()
                            {
                                self.show_emoji_picker = false;
                                self.show_attach_panel = false;
                            }
                            if self.focus_input {
                                resp.request_focus();
                                self.focus_input = false;
                            }
                            if kb_open_chat {
                                let t = ui.input(|i| i.time);
                                if (t * 2.0) as u64 % 2 == 0 {
                                    let font = egui::TextStyle::Body.resolve(ui.style());
                                    let tw = ui
                                        .painter()
                                        .layout_no_wrap(self.draft.clone(), font, pal.text)
                                        .size()
                                        .x;
                                    let cx = (resp.rect.left() + tw + 2.0)
                                        .min(resp.rect.right() - 2.0);
                                    ui.painter().line_segment(
                                        [
                                            egui::pos2(cx, resp.rect.top() + 2.0),
                                            egui::pos2(cx, resp.rect.bottom() - 2.0),
                                        ],
                                        egui::Stroke::new(2.0_f32, pal.accent),
                                    );
                                }
                                ui.ctx().request_repaint_after(Duration::from_millis(250));
                            }
                            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                actions.do_send = true;
                            }
                        });

                    ui.add_space(4.0);
                    let (btn_rect, btn_resp) =
                        ui.allocate_exact_size(egui::vec2(btn_d, btn_d), egui::Sense::click());
                    let active = if let Some((_, _)) = &self.editing_msg {
                        !self.edit_draft.trim().is_empty()
                    } else {
                        !self.draft.trim().is_empty()
                    };
                    let fill = if active {
                        if btn_resp.hovered() {
                            lighten(pal.accent, 14)
                        } else {
                            pal.accent
                        }
                    } else {
                        pal.bg_input
                    };
                    ui.painter()
                        .circle_filled(btn_rect.center(), btn_d * 0.48, fill);
                    paint_send_icon(
                        ui.painter(),
                        btn_rect.center(),
                        if active {
                            egui::Color32::WHITE
                        } else {
                            pal.text_muted
                        },
                    );
                    if btn_resp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        actions.do_send = true;
                    }
                });

                if self.show_attach_panel {
                    ui.add_space(8.0);
                    let screen_h = ui.ctx().screen_rect().height();
                    let panel_h = if is_mobile {
                        (screen_h * 0.40).clamp(250.0, 350.0)
                    } else {
                        270.0
                    };
                    // Tab header: Media | Files + close
                    ui.horizontal(|ui| {
                        let tab_w = if is_mobile { 104.0 } else { 96.0 };
                        for (tab, label) in [
                            (AttachTab::Media, s.tab_media.as_str()),
                            (AttachTab::Files, s.tab_files.as_str()),
                        ] {
                            let active = self.attach_tab == tab;
                            if ui
                                .add_sized(
                                    [tab_w, 30.0],
                                    egui::Button::new(
                                        egui::RichText::new(label)
                                            .size(13.0)
                                            .strong()
                                            .color(if active {
                                                egui::Color32::WHITE
                                            } else {
                                                pal.text_muted
                                            }),
                                    )
                                    .fill(if active { pal.accent } else { pal.bg_input })
                                    .rounding(egui::Rounding::same(8.0)),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                self.attach_tab = tab;
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("×")
                                            .size(16.0)
                                            .color(pal.text_muted),
                                    )
                                    .frame(false),
                                )
                                .clicked()
                            {
                                self.show_attach_panel = false;
                            }
                        });
                    });
                    ui.add_space(6.0);

                    match self.attach_tab {
                        AttachTab::Media => {
                            if !self.gallery_perm_granted && self.native_ime.is_some() {
                                let box_h = (panel_h - 44.0).max(150.0);
                                ui.allocate_ui(egui::vec2(ui.available_width(), box_h), |ui| {
                                    ui.add_space(22.0);
                                    ui.vertical_centered(|ui| {
                                        ui.label(
                                            egui::RichText::new(&s.gallery_perm_title)
                                                .size(14.5)
                                                .strong()
                                                .color(pal.text),
                                        );
                                        ui.add_space(6.0);
                                        ui.label(
                                            egui::RichText::new(&s.gallery_perm_desc)
                                                .size(12.5)
                                                .color(pal.text_muted),
                                        );
                                        ui.add_space(14.0);
                                        ui.horizontal(|ui| {
                                            ui.add_space(8.0);
                                            if ui
                                                .add_sized(
                                                    [160.0, 36.0],
                                                    egui::Button::new(
                                                        egui::RichText::new(
                                                            &s.gallery_perm_allow_btn,
                                                        )
                                                        .size(13.0)
                                                        .strong()
                                                        .color(egui::Color32::WHITE),
                                                    )
                                                    .fill(pal.accent)
                                                    .rounding(egui::Rounding::same(9.0)),
                                                )
                                                .clicked()
                                            {
                                                actions.request_gallery_perm = true;
                                            }
                                            if ui
                                                .add_sized(
                                                    [120.0, 36.0],
                                                    egui::Button::new(
                                                        egui::RichText::new(&s.settings)
                                                            .size(12.5)
                                                            .color(pal.text),
                                                    )
                                                    .fill(pal.bg_input)
                                                    .rounding(egui::Rounding::same(9.0)),
                                                )
                                                .clicked()
                                            {
                                                actions.open_app_settings = true;
                                            }
                                        });
                                    });
                                });
                            } else {
                                if self.native_ime.is_none() {
                                    if ui
                                        .add_sized(
                                            [ui.available_width(), 32.0],
                                            egui::Button::new(
                                                egui::RichText::new(&s.desktop_pick_media_btn)
                                                    .size(12.5)
                                                    .strong()
                                                    .color(egui::Color32::WHITE),
                                            )
                                            .fill(pal.accent)
                                            .rounding(egui::Rounding::same(9.0)),
                                        )
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        actions.pick_media = true;
                                    }
                                    ui.add_space(6.0);
                                }
                                let desktop_btn_h = if self.native_ime.is_none() { 38.0 } else { 0.0 };
                                let has_sel = !self.gallery_selected.is_empty();
                                let footer_h = if has_sel { 44.0 } else { 0.0 };
                                let list_h =
                                    (panel_h - 46.0 - footer_h - desktop_btn_h).max(110.0);
                                egui::ScrollArea::vertical()
                                    .id_source("attach_media_scroll")
                                    .min_scrolled_height(list_h)
                                    .max_height(list_h)
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        if self.gallery_loading && self.gallery_items.is_empty() {
                                            ui.add_space(40.0);
                                            ui.vertical_centered(|ui| {
                                                ui.label(
                                                    egui::RichText::new(&s.gallery_loading)
                                                        .size(13.0)
                                                        .color(pal.text_muted),
                                                );
                                            });
                                        } else if self.gallery_items.is_empty() {
                                            ui.add_space(36.0);
                                            ui.vertical_centered(|ui| {
                                                ui.label(
                                                    egui::RichText::new(&s.gallery_empty)
                                                        .size(13.0)
                                                        .color(pal.text_muted),
                                                );
                                            });
                                        } else {
                                            let items = self.gallery_items.clone();
                                            let cols = if is_mobile { 4.0 } else { 5.0 };
                                            let gap = 5.0_f32;
                                            let avail = ui.available_width();
                                            let cell = ((avail - gap * (cols - 1.0) - 6.0) / cols)
                                                .clamp(68.0, 110.0);
                                            ui.horizontal_wrapped(|ui| {
                                                ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                                                for (idx, item) in items.iter().enumerate() {
                                                    let (r, resp) = ui.allocate_exact_size(
                                                        egui::vec2(cell, cell),
                                                        egui::Sense::click(),
                                                    );
                                                    ui.painter().rect_filled(
                                                        r,
                                                        egui::Rounding::same(8.0),
                                                        pal.bg_input,
                                                    );
                                                    let thumb_ok = !item.thumb_path.as_os_str().is_empty()
                                                        && self
                                                            .media_cache
                                                            .get_thumb(ui.ctx(), &item.thumb_path)
                                                            .map(|tid| {
                                                                ui.painter().image(
                                                                    tid,
                                                                    r,
                                                                    egui::Rect::from_min_max(
                                                                        egui::pos2(0.0, 0.0),
                                                                        egui::pos2(1.0, 1.0),
                                                                    ),
                                                                    egui::Color32::WHITE,
                                                                );
                                                            })
                                                            .is_some();
                                                    if !thumb_ok && item.kind == "video" {
                                                        let play_c = egui::pos2(
                                                            r.center().x,
                                                            r.center().y - 6.0,
                                                        );
                                                        ui.painter().circle_filled(
                                                            play_c,
                                                            14.0,
                                                            pal.accent,
                                                        );
                                                        let tri = vec![
                                                            egui::pos2(play_c.x - 3.5, play_c.y - 5.5),
                                                            egui::pos2(play_c.x + 6.0, play_c.y),
                                                            egui::pos2(play_c.x - 3.5, play_c.y + 5.5),
                                                        ];
                                                        ui.painter().add(egui::Shape::convex_polygon(
                                                            tri,
                                                            egui::Color32::WHITE,
                                                            egui::Stroke::NONE,
                                                        ));
                                                    }
                                                    if item.kind == "video" {
                                                        let dur_label = if item.duration.is_empty() {
                                                            "▶".to_owned()
                                                        } else {
                                                            format!("▶ {}", item.duration)
                                                        };
                                                        let badge_w = (dur_label.len() as f32 * 6.5 + 10.0)
                                                            .clamp(28.0, cell - 8.0);
                                                        let b = egui::Rect::from_min_size(
                                                            egui::pos2(
                                                                r.right() - badge_w - 4.0,
                                                                r.bottom() - 20.0,
                                                            ),
                                                            egui::vec2(badge_w, 16.0),
                                                        );
                                                        ui.painter().rect_filled(
                                                            b,
                                                            egui::Rounding::same(5.0),
                                                            egui::Color32::from_black_alpha(175),
                                                        );
                                                        ui.painter().text(
                                                            b.center(),
                                                            egui::Align2::CENTER_CENTER,
                                                            dur_label,
                                                            egui::FontId::proportional(10.0),
                                                            egui::Color32::WHITE,
                                                        );
                                                    } else if item.kind == "gif" {
                                                        let b = egui::Rect::from_min_size(
                                                            egui::pos2(r.left() + 4.0, r.top() + 4.0),
                                                            egui::vec2(28.0, 15.0),
                                                        );
                                                        ui.painter().rect_filled(
                                                            b,
                                                            egui::Rounding::same(4.0),
                                                            egui::Color32::from_black_alpha(175),
                                                        );
                                                        ui.painter().text(
                                                            b.center(),
                                                            egui::Align2::CENTER_CENTER,
                                                            "GIF",
                                                            egui::FontId::proportional(9.5),
                                                            egui::Color32::WHITE,
                                                        );
                                                    }

                                                    // Selection badge (1, 2, 3...)
                                                    let sel_pos = self
                                                        .gallery_selected
                                                        .iter()
                                                        .position(|&s| s == idx);
                                                    let circle_c = egui::pos2(
                                                        r.right() - 13.0,
                                                        r.top() + 13.0,
                                                    );
                                                    if let Some(order) = sel_pos {
                                                        ui.painter().rect_stroke(
                                                            r,
                                                            egui::Rounding::same(8.0),
                                                            egui::Stroke::new(2.5_f32, pal.accent),
                                                        );
                                                        ui.painter().circle_filled(
                                                            circle_c,
                                                            10.0,
                                                            pal.accent,
                                                        );
                                                        ui.painter().text(
                                                            circle_c,
                                                            egui::Align2::CENTER_CENTER,
                                                            (order + 1).to_string(),
                                                            egui::FontId::proportional(11.0),
                                                            egui::Color32::WHITE,
                                                        );
                                                    } else {
                                                        ui.painter().circle_filled(
                                                            circle_c,
                                                            9.0,
                                                            egui::Color32::from_black_alpha(95),
                                                        );
                                                        ui.painter().circle_stroke(
                                                            circle_c,
                                                            9.0,
                                                            egui::Stroke::new(
                                                                1.5_f32,
                                                                egui::Color32::WHITE,
                                                            ),
                                                        );
                                                    }

                                                    if resp
                                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                                        .clicked()
                                                    {
                                                        if let Some(pos) = sel_pos {
                                                            self.gallery_selected.remove(pos);
                                                        } else if self.gallery_selected.len() < 10 {
                                                            self.gallery_selected.push(idx);
                                                        }
                                                    }
                                                }
                                            });
                                        }
                                    });

                                if has_sel {
                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        let count = self.gallery_selected.len();
                                        let send_w = (ui.available_width() - 96.0).max(120.0);
                                        if ui
                                            .add_sized(
                                                [send_w, 36.0],
                                                egui::Button::new(
                                                    egui::RichText::new(i18n::fmt1(
                                                        &s.send_selected_fmt,
                                                        count,
                                                    ))
                                                    .size(13.5)
                                                    .strong()
                                                    .color(egui::Color32::WHITE),
                                                )
                                                .fill(pal.accent)
                                                .rounding(egui::Rounding::same(10.0)),
                                            )
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            actions.send_selected_gallery = true;
                                        }
                                        if ui
                                            .add_sized(
                                                [88.0, 36.0],
                                                egui::Button::new(
                                                    egui::RichText::new(&s.reset_btn)
                                                        .size(12.5)
                                                        .color(pal.text_muted),
                                                )
                                                .fill(pal.bg_input)
                                                .rounding(egui::Rounding::same(10.0)),
                                            )
                                            .clicked()
                                        {
                                            self.gallery_selected.clear();
                                        }
                                    });
                                }
                            }
                        }
                        AttachTab::Files => {
                            if ui
                                .add_sized(
                                    [ui.available_width(), 34.0],
                                    egui::Button::new(
                                        egui::RichText::new(&s.pick_any_file_btn)
                                            .size(12.5)
                                            .strong()
                                            .color(egui::Color32::WHITE),
                                    )
                                    .fill(pal.accent)
                                    .rounding(egui::Rounding::same(9.0)),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                actions.pick_file = true;
                            }
                            ui.add_space(6.0);
                            let list_h = (panel_h - 82.0).max(120.0);
                            egui::ScrollArea::vertical()
                                .id_source("attach_files_scroll")
                                .min_scrolled_height(list_h)
                                .max_height(list_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    if self.picker_file_items.is_empty() {
                                        ui.add_space(28.0);
                                        ui.vertical_centered(|ui| {
                                            ui.label(
                                                egui::RichText::new(&s.pick_any_file_hint)
                                                    .size(12.5)
                                                    .color(pal.text_muted),
                                            );
                                        });
                                    } else {
                                        let items = self.picker_file_items.clone();
                                        for item in &items {
                                            let (badge_txt, badge_col) =
                                                media::file_badge(&item.name);
                                            let (r, resp) = ui.allocate_exact_size(
                                                egui::vec2(ui.available_width(), 44.0),
                                                egui::Sense::click(),
                                            );
                                            if resp.hovered() {
                                                ui.painter().rect_filled(
                                                    r,
                                                    egui::Rounding::same(8.0),
                                                    pal.bg_hover,
                                                );
                                            }
                                            let br = egui::Rect::from_min_size(
                                                egui::pos2(r.left() + 6.0, r.top() + 6.0),
                                                egui::vec2(38.0, 32.0),
                                            );
                                            ui.painter().rect_filled(
                                                br,
                                                egui::Rounding::same(7.0),
                                                badge_col,
                                            );
                                            ui.painter().text(
                                                br.center(),
                                                egui::Align2::CENTER_CENTER,
                                                badge_txt,
                                                egui::FontId::proportional(10.5),
                                                egui::Color32::WHITE,
                                            );
                                            ui.painter().text(
                                                egui::pos2(r.left() + 52.0, r.top() + 14.0),
                                                egui::Align2::LEFT_CENTER,
                                                truncate_chars(&item.name, 30),
                                                egui::FontId::proportional(12.5),
                                                pal.text,
                                            );
                                            ui.painter().text(
                                                egui::pos2(r.left() + 52.0, r.top() + 31.0),
                                                egui::Align2::LEFT_CENTER,
                                                media::format_size(item.size_bytes),
                                                egui::FontId::proportional(11.0),
                                                pal.text_muted,
                                            );
                                            if resp
                                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                                .clicked()
                                            {
                                                actions.send_local_attachment =
                                                    Some((item.path.clone(), true));
                                            }
                                        }
                                    }
                                });
                        }
                    }
                }

                if self.show_emoji_picker {
                    ui.add_space(8.0);
                    let screen_h = ui.ctx().screen_rect().height();
                    let picker_h = if is_mobile {
                        (screen_h * 0.36).clamp(240.0, 340.0)
                    } else {
                        240.0
                    };
                    egui::ScrollArea::vertical()
                        .id_source("emoji_picker_scroll")
                        .min_scrolled_height(picker_h)
                        .max_height(picker_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                                let cell = if is_mobile { 44.0 } else { 36.0 };
                                let icon_sz = if is_mobile { 28.0 } else { 24.0 };
                                for entry in crate::emoji::EMOJIS {
                                    let (r, resp) = ui.allocate_exact_size(
                                        egui::vec2(cell, cell),
                                        egui::Sense::click(),
                                    );
                                    if resp.hovered() {
                                        ui.painter().rect_filled(
                                            r,
                                            egui::Rounding::same(8.0),
                                            pal.bg_hover,
                                        );
                                    }
                                    if let Some(tid) =
                                        self.emoji_atlas.texture_for_entry(ui.ctx(), entry)
                                    {
                                        let ir = egui::Rect::from_center_size(
                                            r.center(),
                                            egui::vec2(icon_sz, icon_sz),
                                        );
                                        ui.painter().image(
                                            tid,
                                            ir,
                                            egui::Rect::from_min_max(
                                                egui::pos2(0.0, 0.0),
                                                egui::pos2(1.0, 1.0),
                                            ),
                                            egui::Color32::WHITE,
                                        );
                                    }
                                    if resp
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        actions.insert_emoji = Some(entry.symbol.to_owned());
                                    }
                                }
                            });
                        });
                }

                if kb_open_chat {
                    ui.add_space(8.0);
                    draw_onscreen_keyboard(
                        ui,
                        pal,
                        self.kb_page,
                        self.kb_shift,
                        &s.send_short,
                        actions,
                        false,
                    );
                }
            });

        let msgs = self.messages.get(&self.selected_chat).cloned();
        let my_id = self.net.my_id.clone();
        let selected_chat_id = self.selected_chat.clone();
        let msg_query = if self.show_msg_search {
            self.msg_search.trim().to_lowercase()
        } else {
            String::new()
        };
        egui::ScrollArea::vertical()
            .id_source(("messages_scroll", &self.selected_chat))
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .show(ui, |ui| {
                ui.add_space(10.0);
                match msgs.as_ref() {
                    Some(list) if !list.is_empty() => {
                        let mut matched_count = 0usize;
                        for (idx, msg) in list.iter().enumerate() {
                            if !msg_query.is_empty() {
                                let in_text = msg.text.to_lowercase().contains(&msg_query);
                                let in_sender = msg.sender_name.to_lowercase().contains(&msg_query);
                                let in_file = msg
                                    .media
                                    .as_ref()
                                    .map(|m| m.filename.to_lowercase().contains(&msg_query))
                                    .unwrap_or(false);
                                if !in_text && !in_sender && !in_file {
                                    continue;
                                }
                            }
                            matched_count += 1;
                            let sender_tex = self
                                .avatar_textures
                                .get(&msg.sender_id)
                                .map(|t| t.id());
                            let ev = draw_message_bubble(
                                ui,
                                pal,
                                is_mobile,
                                msg,
                                &my_id,
                                is_group,
                                idx,
                                &mut self.emoji_atlas,
                                sender_tex,
                                &mut self.media_cache,
                                &self.data_dir,
                            );
                            if let Some(ev) = ev {
                                match ev {
                                    BubbleEvent::Copy(t) => actions.copy_text = Some(t),
                                    BubbleEvent::OpenActions => {
                                        actions.open_msg_actions =
                                            Some((msg.msg_id, msg.text.clone(), msg.outgoing));
                                    }
                                    BubbleEvent::ToggleReaction(emoji) => {
                                        actions.toggle_reaction =
                                            Some((selected_chat_id.clone(), msg.msg_id, emoji));
                                    }
                                    BubbleEvent::Edit => {
                                        actions.start_edit_msg = Some((
                                            selected_chat_id.clone(),
                                            msg.msg_id,
                                            msg.text.clone(),
                                        ));
                                    }
                                    BubbleEvent::Delete => {
                                        actions.delete_msg =
                                            Some((selected_chat_id.clone(), msg.msg_id));
                                    }
                                    BubbleEvent::Reply => {
                                        let prev = if !msg.text.trim().is_empty() {
                                            truncate_chars(&msg.text, 56)
                                        } else if let Some(att) = &msg.media {
                                            match att.kind.as_str() {
                                                "video" => i18n::fmt1(
                                                    &s.media_video_fmt,
                                                    &att.filename,
                                                ),
                                                "gif" => s.media_gif.clone(),
                                                "file" => format!(
                                                    "{}: {}",
                                                    s.media_file, att.filename
                                                ),
                                                _ => s.media_photo.clone(),
                                            }
                                        } else {
                                            String::new()
                                        };
                                        actions.start_reply = Some((
                                            selected_chat_id.clone(),
                                            ReplyRef {
                                                msg_id: msg.msg_id,
                                                sender_name: msg.sender_name.clone(),
                                                preview: prev,
                                            },
                                        ));
                                    }
                                    BubbleEvent::OpenMedia(att) => {
                                        actions.open_media_viewer = Some(att);
                                    }
                                    BubbleEvent::OpenExternalMedia(att) => {
                                        actions.open_external_media = Some(att);
                                    }
                                }
                            }
                            ui.add_space(4.0);
                        }
                        if matched_count == 0 && !msg_query.is_empty() {
                            ui.add_space(40.0);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    egui::RichText::new(&s.no_messages_found)
                                        .size(13.0)
                                        .color(pal.text_muted),
                                );
                            });
                        }
                    }
                    _ => {
                        let h = ui.available_height();
                        ui.add_space((h * 0.36).max(24.0));
                        ui.vertical_centered(|ui| {
                            egui::Frame::none()
                                .fill(pal.bg_panel)
                                .rounding(egui::Rounding::same(14.0))
                                .inner_margin(egui::Margin::symmetric(18.0, 12.0))
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new(&s.empty_chat_title)
                                            .size(14.0)
                                            .strong()
                                            .color(pal.text),
                                    );
                                    ui.add_space(4.0);
                                    ui.label(
                                        egui::RichText::new(&s.empty_chat_subtitle)
                                            .size(12.0)
                                            .color(pal.text_muted),
                                    );
                                });
                        });
                    }
                }
                ui.add_space(10.0);
            });
    }

    fn render_settings_content(
        &mut self,
        ui: &mut egui::Ui,
        pal: Palette,
        is_mobile: bool,
        online_count: usize,
        actions: &mut UiActions,
    ) {
        let s = i18n::tr();
        let kb_open_name = self.show_soft_kb && self.kb_target == KbTarget::Name;

        egui::TopBottomPanel::top("settings_header")
            .frame(
                egui::Frame::none()
                    .fill(pal.bg_panel)
                    .inner_margin(egui::Margin::symmetric(14.0, 10.0)),
            )
            .show_inside(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add_sized(
                            [92.0, 34.0],
                            egui::Button::new(
                                egui::RichText::new(&s.back_btn)
                                    .size(13.5)
                                    .strong()
                                    .color(pal.accent),
                            )
                            .fill(pal.bg_input)
                            .rounding(egui::Rounding::same(8.0)),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        actions.go_back = true;
                    }
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(&s.settings)
                            .size(17.0)
                            .strong()
                            .color(pal.text),
                    );
                });
            });

        if kb_open_name {
            egui::TopBottomPanel::bottom("settings_kb")
                .frame(
                    egui::Frame::none()
                        .fill(pal.bg_panel)
                        .inner_margin(egui::Margin::symmetric(8.0, 8.0)),
                )
                .show_inside(ui, |ui| {
                    draw_onscreen_keyboard(
                        ui,
                        pal,
                        self.kb_page,
                        self.kb_shift,
                        "OK",
                        actions,
                        true,
                    );
                });
        }

        let saved_count = self.total_saved_messages();
        let net_label = self.net.network_label();
        let addr_str = self.net.display_addr();
        let notice = self.status_notice.as_ref().map(|(t, e, _)| (t.clone(), *e));

        egui::ScrollArea::vertical()
            .id_source("settings_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Frame::none()
                    .inner_margin(egui::Margin::symmetric(14.0, 14.0))
                    .show(ui, |ui| {
                        settings_card(ui, pal, &s.language_section, |ui| {
                            ui.label(
                                egui::RichText::new(&s.language_subtitle)
                                    .size(12.0)
                                    .color(pal.text_muted),
                            );
                            ui.add_space(8.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                                for pref in LanguagePref::ALL {
                                    let selected = self.settings.language == pref;
                                    let bg = if selected { pal.accent } else { pal.bg_input };
                                    let fg = if selected {
                                        egui::Color32::WHITE
                                    } else {
                                        pal.text
                                    };
                                    let lbl = pref.label(s);
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new(lbl).size(12.5).color(fg),
                                            )
                                            .fill(bg)
                                            .stroke(if selected {
                                                egui::Stroke::new(1.5_f32, pal.accent)
                                            } else {
                                                egui::Stroke::new(1.0_f32, pal.divider)
                                            })
                                            .rounding(egui::Rounding::same(8.0)),
                                        )
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        actions.set_language = Some(pref);
                                    }
                                }
                            });
                        });

                        ui.add_space(12.0);

                        settings_card(ui, pal, &s.avatar_section, |ui| {
                            let my_tex = self.avatar_textures.get(&self.net.my_id).map(|t| t.id());
                            let my_initial = first_initial(&self.settings.device_name);
                            let my_col = avatar_color(&self.net.my_id);
                            ui.horizontal(|ui| {
                                let (av_rect, _) = ui.allocate_exact_size(
                                    egui::vec2(56.0, 56.0),
                                    egui::Sense::hover(),
                                );
                                paint_avatar(
                                    ui.painter(),
                                    av_rect.center(),
                                    28.0,
                                    my_col,
                                    &my_initial,
                                    true,
                                    pal,
                                    my_tex,
                                );
                                ui.add_space(10.0);
                                ui.vertical(|ui| {
                                    ui.label(
                                        egui::RichText::new(&s.avatar_subtitle)
                                            .size(12.0)
                                            .color(pal.text_muted),
                                    );
                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new(&s.choose_photo_btn)
                                                        .size(12.5)
                                                        .color(egui::Color32::WHITE),
                                                )
                                                .fill(pal.accent)
                                                .rounding(egui::Rounding::same(8.0)),
                                            )
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            actions.pick_avatar = true;
                                        }
                                        if my_tex.is_some()
                                            && ui
                                                .add(
                                                    egui::Button::new(
                                                        egui::RichText::new(&s.reset_btn)
                                                            .size(12.5)
                                                            .color(pal.danger),
                                                    )
                                                    .fill(pal.bg_input)
                                                    .rounding(egui::Rounding::same(8.0)),
                                                )
                                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                                .clicked()
                                        {
                                            actions.clear_avatar = true;
                                        }
                                    });
                                });
                            });
                        });

                        ui.add_space(12.0);

                        settings_card(ui, pal, &s.device_name_section, |ui| {
                            ui.label(
                                egui::RichText::new(&s.device_name_subtitle)
                                    .size(12.0)
                                    .color(pal.text_muted),
                            );
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                let (kb_rect, kb_resp) = ui
                                    .allocate_exact_size(egui::vec2(32.0, 30.0), egui::Sense::click());
                                let sys_name_active = self.ime_open && !kb_open_name;
                                let kb_bg = if sys_name_active {
                                    pal.accent
                                } else {
                                    pal.bg_input
                                };
                                let kb_fg = if sys_name_active {
                                    egui::Color32::WHITE
                                } else {
                                    pal.text_muted
                                };
                                ui.painter()
                                    .rect_filled(kb_rect, egui::Rounding::same(7.0), kb_bg);
                                paint_kb_icon(ui.painter(), kb_rect.center(), kb_fg);
                                if kb_resp
                                    .on_hover_text(&s.sys_kb_tooltip)
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    actions.hide_kb = true;
                                    actions.request_system_ime = Some(NativeImeTarget::Name);
                                }
                                if is_mobile
                                    && ui
                                        .add_sized(
                                            [30.0, 30.0],
                                            egui::Button::new(
                                                egui::RichText::new("RU")
                                                    .size(11.0)
                                                    .strong()
                                                    .color(if kb_open_name {
                                                        egui::Color32::WHITE
                                                    } else {
                                                        pal.text_muted
                                                    }),
                                            )
                                            .fill(if kb_open_name {
                                                pal.accent
                                            } else {
                                                pal.bg_input
                                            })
                                            .rounding(egui::Rounding::same(7.0)),
                                        )
                                        .clicked()
                                {
                                    actions.toggle_kb = Some(KbTarget::Name);
                                }

                                let w = (ui.available_width() - 102.0).max(80.0);
                                let resp = ui.add(
                                    egui::TextEdit::singleline(&mut self.name_draft)
                                        .desired_width(w)
                                        .hint_text(&s.device_name_hint),
                                );
                                if is_mobile
                                    && !kb_open_name
                                    && (resp.clicked() || resp.gained_focus())
                                {
                                    actions.request_system_ime = Some(NativeImeTarget::Name);
                                }
                                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                {
                                    actions.save_name = true;
                                }
                                if ui
                                    .add_sized(
                                        [92.0, 30.0],
                                        egui::Button::new(
                                            egui::RichText::new(&s.save_btn)
                                                .size(12.5)
                                                .color(egui::Color32::WHITE),
                                        )
                                        .fill(pal.accent)
                                        .rounding(egui::Rounding::same(8.0)),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    actions.save_name = true;
                                }
                            });
                            if let Some((text, is_err)) = &notice {
                                ui.add_space(4.0);
                                let col = if *is_err { pal.danger } else { pal.online };
                                ui.label(egui::RichText::new(text).size(11.5).color(col));
                            }
                        });

                        ui.add_space(12.0);

                        settings_card(ui, pal, &s.appearance_section, |ui| {
                            ui.label(
                                egui::RichText::new(&s.theme_label)
                                    .size(12.5)
                                    .color(pal.text_muted),
                            );
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                for theme in BaseTheme::all() {
                                    let selected = self.settings.theme == theme;
                                    let bg = if selected { pal.accent } else { pal.bg_input };
                                    let fg = if selected {
                                        egui::Color32::WHITE
                                    } else {
                                        pal.text
                                    };
                                    if ui
                                        .add_sized(
                                            [96.0, 32.0],
                                            egui::Button::new(
                                                egui::RichText::new(theme.label())
                                                    .size(13.0)
                                                    .color(fg),
                                            )
                                            .fill(bg)
                                            .stroke(if selected {
                                                egui::Stroke::new(1.5_f32, pal.accent)
                                            } else {
                                                egui::Stroke::new(1.0_f32, pal.divider)
                                            })
                                            .rounding(egui::Rounding::same(9.0)),
                                        )
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        actions.set_theme = Some(theme);
                                    }
                                }
                            });

                            ui.add_space(12.0);
                            ui.label(
                                egui::RichText::new(i18n::fmt1(
                                    &s.accent_label_fmt,
                                    self.settings.accent.label(),
                                ))
                                .size(12.5)
                                .color(pal.text_muted),
                            );
                            ui.add_space(8.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(10.0, 10.0);
                                for accent in AccentColor::all() {
                                    let col = accent.color(self.settings.theme.is_dark());
                                    let selected = self.settings.accent == accent;
                                    let (rect, resp) = ui.allocate_exact_size(
                                        egui::vec2(38.0, 38.0),
                                        egui::Sense::click(),
                                    );
                                    ui.painter().circle_filled(rect.center(), 15.0, col);
                                    if selected {
                                        ui.painter().circle_stroke(
                                            rect.center(),
                                            18.0,
                                            egui::Stroke::new(2.5_f32, pal.text),
                                        );
                                    }
                                    if resp
                                        .on_hover_text(accent.label())
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        actions.set_accent = Some(accent);
                                    }
                                }
                            });

                            ui.add_space(12.0);
                            egui::Frame::none()
                                .fill(pal.bg_chat)
                                .rounding(egui::Rounding::same(10.0))
                                .inner_margin(egui::Margin::symmetric(10.0, 10.0))
                                .show(ui, |ui| {
                                    let sample_in = ChatMessage {
                                        msg_id: 1,
                                        sender_id: "sample".to_owned(),
                                        sender_name: s.preview_friend.clone(),
                                        text: s.preview_msg_in.clone(),
                                        time: "18:45".to_owned(),
                                        outgoing: false,
                                        failed: false,
                                        delivered: true,
                                        edited: false,
                                        reactions: HashMap::new(),
                                        reply_to: None,
                                        media: None,
                                        created_at: Instant::now()
                                            .checked_sub(Duration::from_secs(10))
                                            .unwrap_or_else(Instant::now),
                                    };
                                    let sample_out = ChatMessage {
                                        msg_id: 2,
                                        sender_id: self.net.my_id.clone(),
                                        sender_name: self.settings.device_name.clone(),
                                        text: s.preview_msg_out.clone(),
                                        time: "18:46".to_owned(),
                                        outgoing: true,
                                        failed: false,
                                        delivered: true,
                                        edited: false,
                                        reactions: HashMap::new(),
                                        reply_to: None,
                                        media: None,
                                        created_at: Instant::now()
                                            .checked_sub(Duration::from_secs(10))
                                            .unwrap_or_else(Instant::now),
                                    };
                                    let _ = draw_message_bubble(
                                        ui,
                                        pal,
                                        false,
                                        &sample_in,
                                        &self.net.my_id,
                                        false,
                                        9001,
                                        &mut self.emoji_atlas,
                                        None,
                                        &mut self.media_cache,
                                        &self.data_dir,
                                    );
                                    ui.add_space(4.0);
                                    let _ = draw_message_bubble(
                                        ui,
                                        pal,
                                        false,
                                        &sample_out,
                                        &self.net.my_id,
                                        false,
                                        9002,
                                        &mut self.emoji_atlas,
                                        None,
                                        &mut self.media_cache,
                                        &self.data_dir,
                                    );
                                });
                        });

                        ui.add_space(12.0);

                        settings_card(ui, pal, &s.notifications_section, |ui| {
                            if ui
                                .checkbox(
                                    &mut self.settings.notifications_enabled,
                                    egui::RichText::new(&s.notifications_enable)
                                        .size(13.5)
                                        .color(pal.text),
                                )
                                .changed()
                            {
                                actions.save_settings = true;
                            }
                            ui.add_space(4.0);
                            let en = self.settings.notifications_enabled;
                            if ui
                                .add_enabled(
                                    en,
                                    egui::Checkbox::new(
                                        &mut self.settings.notification_preview,
                                        egui::RichText::new(&s.notifications_preview)
                                            .size(13.0)
                                            .color(pal.text),
                                    ),
                                )
                                .changed()
                            {
                                actions.save_settings = true;
                            }

                            #[cfg(any(
                                target_os = "linux",
                                target_os = "android",
                                target_os = "windows"
                            ))]
                            {
                                ui.add_space(4.0);
                                if ui
                                    .add_enabled(
                                        en,
                                        egui::Checkbox::new(
                                            &mut self.settings.os_notifications,
                                            egui::RichText::new(&s.notifications_os)
                                                .size(13.0)
                                                .color(pal.text),
                                        ),
                                    )
                                    .changed()
                                {
                                    actions.save_settings = true;
                                }
                            }

                            ui.add_space(10.0);
                            if ui
                                .add_sized(
                                    [200.0, 32.0],
                                    egui::Button::new(
                                        egui::RichText::new(&s.test_notification_btn)
                                            .size(12.5)
                                            .color(egui::Color32::WHITE),
                                    )
                                    .fill(pal.accent)
                                    .rounding(egui::Rounding::same(8.0)),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                actions.test_notification = true;
                            }
                        });

                        ui.add_space(12.0);

                        settings_card(ui, pal, &s.history_net_section, |ui| {
                            ui.label(
                                egui::RichText::new(i18n::fmt1(&s.wifi_subnet_fmt, &net_label))
                                    .size(13.0)
                                    .color(pal.text),
                            );
                            ui.label(
                                egui::RichText::new(i18n::fmt1(
                                    &s.saved_msgs_count_fmt,
                                    saved_count,
                                ))
                                .size(12.5)
                                .color(pal.text_muted),
                            );
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    egui::RichText::new(i18n::fmt1(&s.my_address_fmt, &addr_str))
                                        .size(12.5)
                                        .color(pal.text),
                                );
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new(&s.action_copy)
                                                .size(12.0)
                                                .color(pal.accent),
                                        )
                                        .fill(pal.bg_input)
                                        .rounding(egui::Rounding::same(7.0)),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    actions.copy_text = Some(addr_str);
                                }
                            });
                            ui.label(
                                egui::RichText::new(i18n::fmt1(
                                    &s.devices_online_fmt,
                                    online_count,
                                ))
                                .size(12.0)
                                .color(pal.text_muted),
                            );
                            ui.add_space(8.0);
                            if ui
                                .add_sized(
                                    [240.0, 32.0],
                                    egui::Button::new(
                                        egui::RichText::new(&s.clear_history_btn)
                                            .size(12.5)
                                            .color(egui::Color32::WHITE),
                                    )
                                    .fill(pal.danger)
                                    .rounding(egui::Rounding::same(8.0)),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                actions.clear_history = true;
                            }
                        });

                        ui.add_space(12.0);

                        settings_card(ui, pal, &s.updates_section, |ui| {
                            ui.label(
                                egui::RichText::new(i18n::fmt1(
                                    &s.current_version_fmt,
                                    APP_VERSION,
                                ))
                                .size(13.0)
                                .color(pal.text),
                            );
                            ui.add_space(4.0);
                            match &self.update_state {
                                UpdateState::Idle => {
                                    ui.label(
                                        egui::RichText::new(&s.updates_repo_hint)
                                            .size(12.0)
                                            .color(pal.text_muted),
                                    );
                                }
                                UpdateState::Checking { .. } => {
                                    ui.label(
                                        egui::RichText::new(&s.updates_checking)
                                            .size(12.5)
                                            .color(pal.accent),
                                    );
                                }
                                UpdateState::UpToDate => {
                                    ui.label(
                                        egui::RichText::new(&s.updates_up_to_date)
                                            .size(12.5)
                                            .color(pal.online),
                                    );
                                }
                                UpdateState::Available { version, .. } => {
                                    ui.label(
                                        egui::RichText::new(i18n::fmt1(
                                            &s.updates_available_fmt,
                                            version,
                                        ))
                                        .size(13.0)
                                        .strong()
                                        .color(pal.online),
                                    );
                                }
                                UpdateState::Downloading { version, progress } => {
                                    let txt = if *progress > 0 {
                                        i18n::fmt2(&s.downloading_pct_fmt, version, progress)
                                    } else {
                                        i18n::fmt1(&s.downloading_fmt, version)
                                    };
                                    ui.label(
                                        egui::RichText::new(txt)
                                            .size(12.5)
                                            .color(pal.accent),
                                    );
                                }
                                UpdateState::Error(err) => {
                                    ui.label(
                                        egui::RichText::new(i18n::fmt1(&s.error_fmt, err))
                                            .size(12.0)
                                            .color(pal.danger),
                                    );
                                }
                            }
                            ui.add_space(8.0);
                            ui.horizontal_wrapped(|ui| {
                                let busy = matches!(
                                    self.update_state,
                                    UpdateState::Checking { .. } | UpdateState::Downloading { .. }
                                );
                                if !busy
                                    && ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new(&s.check_updates_btn)
                                                    .size(12.5)
                                                    .color(pal.text),
                                            )
                                            .fill(pal.bg_input)
                                            .rounding(egui::Rounding::same(8.0)),
                                        )
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                {
                                    actions.check_update = true;
                                }
                                if matches!(self.update_state, UpdateState::Available { .. })
                                    && ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new(&s.download_update_btn)
                                                    .size(12.5)
                                                    .color(egui::Color32::WHITE),
                                            )
                                            .fill(pal.accent)
                                            .rounding(egui::Rounding::same(8.0)),
                                        )
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                {
                                    actions.install_update = true;
                                }
                            });
                        });

                        ui.add_space(12.0);

                        settings_card(ui, pal, &s.about_section, |ui| {
                            ui.label(
                                egui::RichText::new(format!("LANgram v{}", APP_VERSION))
                                    .size(14.0)
                                    .strong()
                                    .color(pal.text),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(&s.about_desc)
                                    .size(12.5)
                                    .color(pal.text_muted),
                            );
                            ui.add_space(6.0);
                            ui.hyperlink_to(
                                egui::RichText::new("github.com/Cactusoid12/LANgram")
                                    .size(12.5)
                                    .color(pal.accent),
                                "https://github.com/Cactusoid12/LANgram",
                            );
                        });

                        ui.add_space(20.0);
                    });
            });
    }

    fn render_msg_action_sheet(
        &mut self,
        ctx: &egui::Context,
        pal: Palette,
        is_mobile: bool,
        actions: &mut UiActions,
    ) {
        let Some((chat_id, msg_id, text, outgoing)) = self.msg_action_target.clone() else {
            return;
        };
        let msg_id = &msg_id;
        let text = &text;
        let outgoing = &outgoing;
        let my_id = self.net.my_id.clone();
        let current_reactions = self
            .messages
            .get(&chat_id)
            .and_then(|q| q.iter().find(|m| m.msg_id == *msg_id))
            .map(|m| m.reactions.clone());
        let current_reactions = current_reactions.as_ref();
        let my_id = &my_id;

        let max_w = (ctx.screen_rect().width() - 28.0).clamp(240.0, 360.0);
        let y_offset = if is_mobile { -68.0 } else { -24.0 };
        egui::Area::new(egui::Id::new("msg_action_sheet"))
            .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, y_offset))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(pal.bg_panel)
                    .stroke(egui::Stroke::new(1.5_f32, pal.accent))
                    .rounding(egui::Rounding::same(16.0))
                    .inner_margin(egui::Margin::symmetric(12.0, 10.0))
                    .show(ui, |ui| {
                        ui.set_max_width(max_w);
                        ui.vertical(|ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                                for &emoji in REACTION_EMOJIS {
                                    let active = current_reactions
                                        .and_then(|r| r.get(emoji))
                                        .map(|u| u.contains(my_id))
                                        .unwrap_or(false);
                                    let bg = if active { pal.accent } else { pal.bg_input };
                                    let (r, resp) = ui.allocate_exact_size(
                                        egui::vec2(38.0, 36.0),
                                        egui::Sense::click(),
                                    );
                                    ui.painter().rect_filled(
                                        r,
                                        egui::Rounding::same(10.0),
                                        bg,
                                    );
                                    if let Some(tid) = self.emoji_atlas.texture_for(ctx, emoji) {
                                        let ir = egui::Rect::from_center_size(
                                            r.center(),
                                            egui::vec2(22.0, 22.0),
                                        );
                                        ui.painter().image(
                                            tid,
                                            ir,
                                            egui::Rect::from_min_max(
                                                egui::pos2(0.0, 0.0),
                                                egui::pos2(1.0, 1.0),
                                            ),
                                            egui::Color32::WHITE,
                                        );
                                    } else {
                                        ui.painter().text(
                                            r.center(),
                                            egui::Align2::CENTER_CENTER,
                                            emoji,
                                            egui::FontId::proportional(18.0),
                                            pal.text,
                                        );
                                    }
                                    if resp
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        actions.toggle_reaction =
                                            Some((chat_id.clone(), *msg_id, emoji.to_owned()));
                                    }
                                }
                            });

                            ui.add_space(8.0);
                            paint_divider(ui, pal.divider);
                            ui.add_space(8.0);

                            let s = i18n::tr();
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new(&s.action_reply)
                                                .size(12.5)
                                                .color(pal.accent),
                                        )
                                        .fill(pal.bg_input)
                                        .rounding(egui::Rounding::same(8.0)),
                                    )
                                    .clicked()
                                {
                                    let sender_name = self
                                        .messages
                                        .get(&chat_id)
                                        .and_then(|q| q.iter().find(|m| m.msg_id == *msg_id))
                                        .map(|m| m.sender_name.clone())
                                        .unwrap_or_else(|| s.label_message.clone());
                                    let preview = if !text.trim().is_empty() {
                                        truncate_chars(text, 56)
                                    } else {
                                        s.label_media_file.clone()
                                    };
                                    actions.start_reply = Some((
                                        chat_id.clone(),
                                        ReplyRef {
                                            msg_id: *msg_id,
                                            sender_name,
                                            preview,
                                        },
                                    ));
                                    actions.close_msg_actions = true;
                                }
                                if !text.trim().is_empty()
                                    && ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new(&s.action_copy)
                                                    .size(12.5)
                                                    .color(pal.text),
                                            )
                                            .fill(pal.bg_input)
                                            .rounding(egui::Rounding::same(8.0)),
                                        )
                                        .clicked()
                                {
                                    actions.copy_text = Some(text.clone());
                                    actions.close_msg_actions = true;
                                }
                                if *outgoing {
                                    if !text.trim().is_empty()
                                        && ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new(&s.action_edit)
                                                        .size(12.5)
                                                        .color(pal.accent),
                                                )
                                                .fill(pal.bg_input)
                                                .rounding(egui::Rounding::same(8.0)),
                                            )
                                            .clicked()
                                    {
                                        actions.start_edit_msg =
                                            Some((chat_id.clone(), *msg_id, text.clone()));
                                    }
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new(&s.action_delete)
                                                    .size(12.5)
                                                    .color(egui::Color32::WHITE),
                                            )
                                            .fill(pal.danger)
                                            .rounding(egui::Rounding::same(8.0)),
                                        )
                                        .clicked()
                                    {
                                        actions.delete_msg = Some((chat_id.clone(), *msg_id));
                                    }
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new(&s.action_close)
                                                .size(12.5)
                                                .color(pal.text_muted),
                                        )
                                        .frame(false),
                                    )
                                    .clicked()
                                {
                                    actions.close_msg_actions = true;
                                }
                            });
                        });
                    });
            });
    }

    fn render_toast(&self, ctx: &egui::Context, pal: Palette, actions: &mut UiActions) {
        let Some(toast) = &self.toast else {
            return;
        };
        let max_w = (ctx.screen_rect().width() - 28.0).clamp(220.0, 400.0);
        egui::Area::new(egui::Id::new("notif_toast"))
            .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 12.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(pal.bg_panel)
                    .stroke(egui::Stroke::new(1.5_f32, pal.accent))
                    .rounding(egui::Rounding::same(12.0))
                    .inner_margin(egui::Margin::symmetric(12.0, 9.0))
                    .show(ui, |ui| {
                        ui.set_max_width(max_w);
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.set_max_width((max_w - 115.0).max(110.0));
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.label(
                                    egui::RichText::new(&toast.title)
                                        .size(13.0)
                                        .strong()
                                        .color(pal.accent),
                                );
                                ui.label(
                                    egui::RichText::new(&toast.body)
                                        .size(12.5)
                                        .color(pal.text),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("×")
                                                .size(15.0)
                                                .color(pal.text_muted),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    actions.toast_dismiss = true;
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new(&i18n::tr().action_open)
                                                .size(11.5)
                                                .color(egui::Color32::WHITE),
                                        )
                                        .fill(pal.accent)
                                        .rounding(egui::Rounding::same(7.0)),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    actions.toast_open_chat = Some(toast.chat_id.clone());
                                }
                            });
                        });
                    });
            });
    }
    fn start_avatar_picker(&mut self, _ctx: &egui::Context) {
        if let Some(ime) = &self.native_ime {
            ime.pick_avatar();
            return;
        }
        #[cfg(not(target_os = "android"))]
        {
            let (tx, rx) = mpsc::channel();
            self.desktop_avatar_rx = Some(rx);
            let ctx = _ctx.clone();
            std::thread::spawn(move || {
                let s = i18n::tr();
                let picked = desktop_pick_file_dialog(
                    &s.dialog_pick_avatar,
                    &s.dialog_filter_images,
                    &["png", "jpg", "jpeg"],
                );
                if let Some(path) = picked {
                    let _ = tx.send(path);
                    ctx.request_repaint();
                }
            });
        }
    }

    fn start_media_picker(&mut self, _ctx: &egui::Context, generic_file: bool) {
        if let Some(ime) = &self.native_ime {
            if generic_file {
                ime.pick_file();
            } else {
                ime.pick_media();
            }
            return;
        }
        #[cfg(not(target_os = "android"))]
        {
            let (tx, rx) = mpsc::channel();
            self.desktop_media_rx = Some(rx);
            let ctx = _ctx.clone();
            std::thread::spawn(move || {
                let s = i18n::tr();
                let picked = if generic_file {
                    desktop_pick_file_dialog(&s.dialog_pick_file, &s.dialog_filter_all, &[])
                } else {
                    desktop_pick_file_dialog(
                        &s.dialog_pick_media,
                        &s.dialog_filter_media,
                        &["png", "jpg", "jpeg", "gif", "mp4", "webm", "mov", "mkv"],
                    )
                };
                if let Some(path) = picked {
                    let _ = tx.send((path, generic_file));
                    ctx.request_repaint();
                }
            });
        }
    }

    fn poll_gallery(&mut self, ctx: &egui::Context) {
        if !self.show_attach_panel {
            return;
        }
        let Some(ime) = &self.native_ime else {
            return;
        };
        if !self.gallery_perm_granted {
            if ime.has_gallery_permission() {
                self.gallery_perm_granted = true;
                self.gallery_loading = true;
                ime.load_android_gallery();
                ctx.request_repaint_after(Duration::from_millis(120));
            } else {
                ctx.request_repaint_after(Duration::from_millis(350));
            }
            return;
        }
        if self.gallery_loading {
            if let Some(raw) = ime.poll_android_gallery() {
                self.gallery_loading = false;
                let mut items = Vec::new();
                for line in raw.lines() {
                    let parts: Vec<&str> = line.split('\t').collect();
                    if parts.len() >= 6 {
                        items.push(GalleryItem {
                            uri: parts[0].to_owned(),
                            kind: parts[1].to_owned(),
                            name: parts[2].to_owned(),
                            _size_bytes: parts[3].parse::<u64>().unwrap_or(0),
                            duration: parts[4].to_owned(),
                            thumb_path: PathBuf::from(parts[5]),
                            is_android_uri: true,
                        });
                    }
                }
                self.gallery_items = items;
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(Duration::from_millis(150));
            }
        }
    }

    fn poll_media_pick(&mut self) {
        if let Some(ime) = &self.native_ime {
            if let Some(info) = ime.poll_picked_media() {
                if let Some(err) = info.strip_prefix("ERR:") {
                    self.status_notice = Some((err.to_owned(), true, Instant::now()));
                } else {
                    let mut parts = info.splitn(3, '\n');
                    let kind = parts.next().unwrap_or("image").to_owned();
                    let filename = parts.next().unwrap_or("media").to_owned();
                    let path_str = parts.next().unwrap_or("");
                    if let Ok(bytes) = std::fs::read(path_str) {
                        let _ = std::fs::remove_file(path_str);
                        self.send_media_attachment(kind, filename, bytes);
                    }
                }
            }
        }
        if let Some(rx) = &self.desktop_media_rx {
            if let Ok((path, generic_file)) = rx.try_recv() {
                self.desktop_media_rx = None;
                let res = if generic_file {
                    media::prepare_desktop_file(&path)
                } else {
                    media::prepare_desktop_media(&path)
                };
                match res {
                    Ok((kind, filename, bytes)) => {
                        self.send_media_attachment(kind, filename, bytes);
                    }
                    Err(e) => {
                        self.status_notice = Some((e, true, Instant::now()));
                    }
                }
            }
        }
    }

    fn send_media_attachment(&mut self, kind: String, filename: String, bytes: Vec<u8>) {
        let chat_id = self.selected_chat.clone();
        let is_group = chat_id == GENERAL_CHAT_ID;
        let targets: Vec<SocketAddr> = if is_group {
            self.peers
                .values()
                .filter(|p| p.online)
                .map(|p| p.addr)
                .collect()
        } else if let Some(peer) = self.peers.get(&chat_id) {
            vec![peer.addr]
        } else {
            Vec::new()
        };

        let failed = !is_group && targets.is_empty();
        let msg_id = self.net.next_msg_id();
        let size_bytes = bytes.len() as u64;
        let Some(local_file) = media::save_media_file(&self.data_dir, msg_id, &filename, &bytes)
        else {
            self.status_notice = Some((
                i18n::tr().err_save_media_local.clone(),
                true,
                Instant::now(),
            ));
            return;
        };

        let caption = self.draft.trim().to_owned();
        if !caption.is_empty() {
            self.draft.clear();
            self.drafts.remove(&chat_id);
        }
        let reply_to = self
            .replying_to
            .as_ref()
            .filter(|(cid, _)| cid == &chat_id)
            .map(|(_, r)| r.clone());
        if reply_to.is_some() {
            self.replying_to = None;
        }

        let attachment = MediaAttachment {
            kind: kind.clone(),
            filename: filename.clone(),
            local_file,
            size_bytes,
        };

        self.push_message(
            &chat_id,
            ChatMessage {
                msg_id,
                sender_id: self.net.my_id.clone(),
                sender_name: self.settings.device_name.clone(),
                text: caption.clone(),
                time: now_hhmm(),
                outgoing: true,
                failed,
                delivered: false,
                edited: false,
                reactions: HashMap::new(),
                reply_to: reply_to.clone(),
                media: Some(attachment),
                created_at: Instant::now(),
            },
            false,
        );

        if !targets.is_empty() {
            self.net.send_media(
                chat_id, msg_id, targets, is_group, kind, filename, caption, bytes, reply_to,
            );
        }
    }

    fn open_external_media_attachment(&self, att: &MediaAttachment) {
        let mime = media::mime_for(&att.kind, &att.filename);
        if let Some(ime) = &self.native_ime {
            ime.open_external_media(&att.local_file, mime);
            return;
        }
        #[cfg(not(target_os = "android"))]
        {
            if let Some(dir) = &self.data_dir {
                let path = dir.join("media").join(&att.local_file);
                desktop_open_path(&path);
            }
        }
    }

    fn render_media_viewer(&mut self, ctx: &egui::Context, pal: Palette, actions: &mut UiActions) {
        let Some(att) = self.media_viewer.clone() else {
            return;
        };
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("media_viewer_overlay"))
            .fixed_pos(screen.min)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let (bg_rect, bg_resp) =
                    ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(
                    bg_rect,
                    egui::Rounding::ZERO,
                    egui::Color32::from_black_alpha(225),
                );
                if bg_resp.clicked() {
                    actions.close_media_viewer = true;
                }

                // Top bar with filename & close/open buttons
                let top_rect = egui::Rect::from_min_size(
                    egui::pos2(screen.left() + 14.0, screen.top() + 44.0),
                    egui::vec2(screen.width() - 28.0, 42.0),
                );
                ui.allocate_ui_at_rect(top_rect, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(truncate_chars(&att.filename, 28))
                                .size(14.0)
                                .strong()
                                .color(egui::Color32::WHITE),
                        );
                        let s = i18n::tr();
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new(&s.action_close)
                                            .size(13.0)
                                            .color(egui::Color32::WHITE),
                                    )
                                    .fill(pal.danger)
                                    .rounding(egui::Rounding::same(8.0)),
                                )
                                .clicked()
                            {
                                actions.close_media_viewer = true;
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new(&s.action_open)
                                            .size(13.0)
                                            .color(egui::Color32::WHITE),
                                    )
                                    .fill(pal.accent)
                                    .rounding(egui::Rounding::same(8.0)),
                                )
                                .clicked()
                            {
                                actions.open_external_media = Some(att.clone());
                            }
                        });
                    });
                });

                // Centered full image / animated GIF
                if let Some((tex_id, [w, h])) =
                    self.media_cache.get_texture(ctx, &self.data_dir, &att)
                {
                    let max_w = (screen.width() - 32.0).max(100.0);
                    let max_h = (screen.height() - 140.0).max(100.0);
                    let scale = (max_w / w.max(1.0)).min(max_h / h.max(1.0)).min(2.5);
                    let disp = egui::vec2(w * scale, h * scale);
                    let img_rect = egui::Rect::from_center_size(
                        egui::pos2(screen.center().x, screen.center().y + 16.0),
                        disp,
                    );
                    ui.painter().image(
                        tex_id,
                        img_rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::WHITE,
                    );
                }
            });
    }

    fn poll_avatar_pick(&mut self, ctx: &egui::Context) {
        let mut picked: Option<PathBuf> = None;
        if let Some(ime) = &self.native_ime {
            picked = ime.poll_picked_avatar();
        }
        if picked.is_none() {
            if let Some(rx) = &self.desktop_avatar_rx {
                if let Ok(p) = rx.try_recv() {
                    picked = Some(p);
                    self.desktop_avatar_rx = None;
                }
            }
        }
        if let Some(path) = picked {
            self.apply_my_avatar_from_file(ctx, path);
        }
    }

    fn apply_my_avatar_from_file(&mut self, ctx: &egui::Context, path: PathBuf) {
        let Ok(raw) = std::fs::read(&path) else {
            self.status_notice = Some((
                i18n::tr().err_read_image.clone(),
                true,
                Instant::now(),
            ));
            return;
        };
        let Some((hash, png_bytes)) = process_avatar_bytes(&raw) else {
            self.status_notice = Some((
                i18n::tr().err_unsupported_image_png_jpg.clone(),
                true,
                Instant::now(),
            ));
            return;
        };
        if let Some(dir) = &self.data_dir {
            let _ = std::fs::create_dir_all(dir);
            let _ = std::fs::write(dir.join("my_avatar.png"), &png_bytes);
        }
        if let Some(tex) = load_circular_avatar_texture(
            ctx,
            &format!("avatar_{}", self.net.my_id),
            &png_bytes,
        ) {
            self.avatar_textures.insert(self.net.my_id.clone(), tex);
        }
        self.settings.avatar_hash = Some(hash.clone());
        self.settings.save(&self.settings_path);
        let online_targets: Vec<SocketAddr> = self
            .peers
            .values()
            .filter(|p| p.online)
            .map(|p| p.addr)
            .collect();
        self.net
            .set_avatar(Some((hash, png_bytes)), online_targets);
        self.status_notice = Some((i18n::tr().avatar_updated.clone(), false, Instant::now()));
    }

    fn start_update_check(&mut self, ctx: &egui::Context, manual: bool) {
        if matches!(
            self.update_state,
            UpdateState::Checking { .. } | UpdateState::Downloading { .. }
        ) {
            return;
        }
        self.update_state = UpdateState::Checking { manual };
        if let Some(ime) = &self.native_ime {
            ime.check_update();
            ctx.request_repaint_after(Duration::from_millis(300));
            return;
        }
        #[cfg(not(target_os = "android"))]
        {
            let (tx, rx) = mpsc::channel();
            self.desktop_update_check_rx = Some(rx);
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let s = i18n::tr();
                let res = (|| -> Result<String, String> {
                    let mut cmd = std::process::Command::new(if cfg!(target_os = "windows") {
                        "curl.exe"
                    } else {
                        "curl"
                    });
                    cmd.args([
                        "-fsSL",
                        "--connect-timeout",
                        "8",
                        "--max-time",
                        "12",
                        "-H",
                        if cfg!(target_os = "windows") {
                            "User-Agent: LANgram-Windows"
                        } else {
                            "User-Agent: LANgram-Linux"
                        },
                        "-H",
                        "Accept: application/vnd.github+json",
                        "https://api.github.com/repos/Cactusoid12/LANgram/releases/latest",
                    ]);
                    #[cfg(target_os = "windows")]
                    {
                        use std::os::windows::process::CommandExt;
                        cmd.creation_flags(0x0800_0000);
                    }
                    let out = cmd.output().map_err(|e| format!("curl: {}", e))?;
                    if !out.status.success() {
                        return Err(s.err_github_unreachable.clone());
                    }
                    let val: serde_json::Value = serde_json::from_slice(&out.stdout)
                        .map_err(|_| s.err_invalid_json.clone())?;
                    let tag = val
                        .get("tag_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim();
                    let mut url = String::new();
                    if let Some(assets) = val.get("assets").and_then(|v| v.as_array()) {
                        for a in assets {
                            let name = a
                                .get("name")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_lowercase();
                            let matches_platform = if cfg!(target_os = "windows") {
                                name.contains("windows") || name.ends_with(".exe")
                            } else {
                                name.contains("linux")
                            };
                            if matches_platform {
                                if let Some(u) =
                                    a.get("browser_download_url").and_then(|v| v.as_str())
                                {
                                    url = u.to_owned();
                                    break;
                                }
                            }
                        }
                    }
                    Ok(format!("OK:{}\n{}", tag, url))
                })();
                let msg = match res {
                    Ok(s) => s,
                    Err(e) => format!("ERR:{}", e),
                };
                let _ = tx.send(msg);
                ctx.request_repaint();
            });
        }
    }

    fn start_update_download(&mut self, ctx: &egui::Context) {
        let UpdateState::Available {
            version,
            download_url,
        } = self.update_state.clone()
        else {
            return;
        };
        if download_url.is_empty() {
            self.update_state = UpdateState::Error(i18n::tr().err_no_platform_asset.clone());
            return;
        }
        self.update_state = UpdateState::Downloading {
            version: version.clone(),
            progress: 0,
        };
        if let Some(ime) = &self.native_ime {
            ime.download_and_install_update(&download_url);
            ctx.request_repaint_after(Duration::from_millis(200));
            return;
        }
        #[cfg(not(target_os = "android"))]
        {
            let (tx, rx) = mpsc::channel();
            self.desktop_update_dl_rx = Some(rx);
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let s = i18n::tr();
                let res = (|| -> Result<(), String> {
                    let cur_exe = std::env::current_exe()
                        .map_err(|e| format!("current_exe: {}", e))?;
                    let tmp_path = PathBuf::from(format!("{}.new", cur_exe.display()));
                    let mut cmd = std::process::Command::new(if cfg!(target_os = "windows") {
                        "curl.exe"
                    } else {
                        "curl"
                    });
                    cmd.args([
                        "-fL",
                        "--connect-timeout",
                        "10",
                        "--max-time",
                        "120",
                        "-o",
                        tmp_path.to_str().ok_or("bad path")?,
                        &download_url,
                    ]);
                    #[cfg(target_os = "windows")]
                    {
                        use std::os::windows::process::CommandExt;
                        cmd.creation_flags(0x0800_0000);
                    }
                    let out = cmd.output().map_err(|e| format!("curl: {}", e))?;
                    if !out.status.success() {
                        let _ = std::fs::remove_file(&tmp_path);
                        return Err(s.err_download_failed.clone());
                    }
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        let _ = std::fs::set_permissions(
                            &tmp_path,
                            std::fs::Permissions::from_mode(0o755),
                        );
                    }
                    #[cfg(target_os = "windows")]
                    {
                        let old_path = PathBuf::from(format!("{}.old", cur_exe.display()));
                        let _ = std::fs::remove_file(&old_path);
                        let _ = std::fs::rename(&cur_exe, &old_path);
                    }
                    std::fs::rename(&tmp_path, &cur_exe)
                        .map_err(|e| i18n::fmt1(&s.err_replace_binary_fmt, e))?;
                    let _ = std::process::Command::new(&cur_exe).spawn();
                    Ok(())
                })();
                let _ = tx.send(res);
                ctx.request_repaint();
            });
        }
    }

    fn poll_updates(&mut self, ctx: &egui::Context) {
        if !self.update_auto_started && self.started_at.elapsed() >= Duration::from_secs(2) {
            self.update_auto_started = true;
            self.start_update_check(ctx, false);
        }

        if let UpdateState::Checking { manual } = self.update_state {
            let mut raw_res: Option<String> = None;
            if let Some(ime) = &self.native_ime {
                raw_res = ime.poll_update_check();
                if raw_res.is_none() {
                    ctx.request_repaint_after(Duration::from_millis(250));
                }
            } else if let Some(rx) = &self.desktop_update_check_rx {
                if let Ok(r) = rx.try_recv() {
                    raw_res = Some(r);
                    self.desktop_update_check_rx = None;
                }
            }
            if let Some(res) = raw_res {
                if let Some(body) = res.strip_prefix("OK:") {
                    let mut parts = body.splitn(2, '\n');
                    let tag = parts.next().unwrap_or("").trim().trim_start_matches('v');
                    let url = parts.next().unwrap_or("").trim().to_owned();
                    if !tag.is_empty() && is_newer_version(tag, APP_VERSION) && !url.is_empty() {
                        self.update_banner_dismissed = false;
                        self.update_state = UpdateState::Available {
                            version: tag.to_owned(),
                            download_url: url,
                        };
                    } else if manual {
                        self.update_state = UpdateState::UpToDate;
                    } else {
                        self.update_state = UpdateState::Idle;
                    }
                } else if manual {
                    let err = res.strip_prefix("ERR:").unwrap_or(&res).to_owned();
                    self.update_state = UpdateState::Error(err);
                } else {
                    self.update_state = UpdateState::Idle;
                }
            }
        }

        if let UpdateState::Downloading { ref version, .. } = self.update_state.clone() {
            if let Some(ime) = &self.native_ime {
                if let Some((p, err)) = ime.poll_update_progress() {
                    if p == 101 {
                        self.update_state = UpdateState::Idle;
                        self.status_notice = Some((
                            i18n::tr().installer_opened.clone(),
                            false,
                            Instant::now(),
                        ));
                    } else if p == -2 {
                        self.update_state = UpdateState::Error(err);
                    } else {
                        self.update_state = UpdateState::Downloading {
                            version: version.clone(),
                            progress: p,
                        };
                        ctx.request_repaint_after(Duration::from_millis(150));
                    }
                } else {
                    ctx.request_repaint_after(Duration::from_millis(150));
                }
            } else if let Some(rx) = &self.desktop_update_dl_rx {
                if let Ok(res) = rx.try_recv() {
                    self.desktop_update_dl_rx = None;
                    match res {
                        Ok(()) => {
                            self.save_history();
                            self.net.shutdown();
                            std::process::exit(0);
                        }
                        Err(e) => {
                            self.update_state = UpdateState::Error(e);
                        }
                    }
                }
            }
        }
    }

    fn clear_my_avatar(&mut self) {
        if let Some(dir) = &self.data_dir {
            let _ = std::fs::remove_file(dir.join("my_avatar.png"));
        }
        self.avatar_textures.remove(&self.net.my_id);
        self.settings.avatar_hash = None;
        self.settings.save(&self.settings_path);
        self.net.set_avatar(None, Vec::new());
        self.status_notice = Some((i18n::tr().avatar_cleared.clone(), false, Instant::now()));
    }
}

impl eframe::App for LanGramApp {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_history();
        self.net.shutdown();
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let is_mobile = ctx.screen_rect().width() < 600.0;
        self.last_is_mobile = is_mobile;
        self.net.mark_ui_alive();

        self.poll_network(ctx);
        self.poll_avatar_pick(ctx);
        self.poll_gallery(ctx);
        self.poll_media_pick();
        self.poll_updates(ctx);

        let total_unread: usize = self.unread.values().sum();
        if total_unread != self.last_title_unread {
            self.last_title_unread = total_unread;
            #[cfg(not(target_os = "android"))]
            {
                let title = if total_unread > 0 {
                    format!("({}) LANgram", total_unread)
                } else {
                    "LANgram".to_owned()
                };
                ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
            }
        }

        let pal = self.palette();
        let online_count = self.peers.values().filter(|p| p.online).count();
        let sorted_peers = self.sorted_peers();
        let mut actions = UiActions::default();

        self.handle_back_gesture(ctx, is_mobile, pal, &mut actions);

        if is_mobile {
            egui::TopBottomPanel::top("android_status_bar_spacer")
                .exact_height(38.0)
                .frame(egui::Frame::none().fill(pal.bg_panel))
                .show(ctx, |_ui| {});
            let nav_inset = self
                .native_ime
                .as_ref()
                .map(|ime| ime.bottom_inset_dp())
                .unwrap_or(14.0);
            let bottom_pad = if nav_inset > 0.0 {
                nav_inset.max(18.0) + 8.0
            } else {
                14.0
            };
            egui::TopBottomPanel::bottom("android_nav_bar_spacer")
                .exact_height(bottom_pad)
                .frame(egui::Frame::none().fill(pal.bg_panel))
                .show(ctx, |_ui| {});
            egui::CentralPanel::default()
                .frame(egui::Frame::none().fill(if self.mobile_in_chat && !self.show_settings {
                    pal.bg_chat
                } else {
                    pal.bg_panel
                }))
                .show(ctx, |ui| {
                    if self.show_settings {
                        self.render_settings_content(ui, pal, true, online_count, &mut actions);
                    } else if self.mobile_in_chat {
                        self.render_chat_content(ui, pal, true, online_count, &mut actions);
                    } else {
                        self.render_sidebar_content(
                            ui,
                            pal,
                            true,
                            &sorted_peers,
                            online_count,
                            &mut actions,
                        );
                    }
                });
        } else {
            egui::SidePanel::left("sidebar")
                .resizable(true)
                .default_width(255.0)
                .min_width(200.0)
                .max_width(360.0)
                .frame(egui::Frame::none().fill(pal.bg_panel))
                .show(ctx, |ui| {
                    self.render_sidebar_content(
                        ui,
                        pal,
                        false,
                        &sorted_peers,
                        online_count,
                        &mut actions,
                    );
                });

            egui::CentralPanel::default()
                .frame(egui::Frame::none().fill(pal.bg_chat))
                .show(ctx, |ui| {
                    if self.show_settings {
                        self.render_settings_content(ui, pal, false, online_count, &mut actions);
                    } else {
                        self.render_chat_content(ui, pal, false, online_count, &mut actions);
                    }
                });
        }

        self.render_toast(ctx, pal, &mut actions);
        self.render_media_viewer(ctx, pal, &mut actions);
        self.render_msg_action_sheet(ctx, pal, is_mobile, &mut actions);

        // Опрос нативного Android-окна ввода (полная поддержка кириллицы/эмодзи/подсказок)
        if let Some(poll) = self.native_ime.as_ref().and_then(|b| b.poll()) {
            match poll.target {
                NativeImeTarget::Chat => {
                    if poll.submitted {
                        self.draft = poll.text;
                        actions.do_send = true;
                    } else if poll.is_open {
                        self.draft = poll.text;
                    }
                }
                NativeImeTarget::Name => {
                    if poll.submitted {
                        self.name_draft = poll.text;
                        actions.save_name = true;
                    } else if poll.is_open {
                        self.name_draft = poll.text;
                    }
                }
                NativeImeTarget::ManualAddr => {
                    if poll.submitted {
                        self.manual_addr = poll.text;
                        actions.do_connect = true;
                    } else if poll.is_open {
                        self.manual_addr = poll.text;
                    }
                }
                NativeImeTarget::Edit => {
                    if poll.submitted {
                        if let Some((cid, mid)) = self.editing_msg.take() {
                            self.apply_edit_local_and_send(cid, mid, poll.text);
                        }
                        self.edit_draft.clear();
                    } else if poll.is_open {
                        self.edit_draft = poll.text;
                    } else if poll.closed {
                        self.editing_msg = None;
                        self.edit_draft.clear();
                    }
                }
                NativeImeTarget::MsgSearch => {
                    if poll.submitted || poll.is_open {
                        self.msg_search = poll.text;
                    }
                }
                NativeImeTarget::ChatSearch => {
                    if poll.submitted || poll.is_open {
                        self.chat_search = poll.text;
                    }
                }
            }
            self.ime_open = poll.is_open && !poll.closed && !poll.submitted;
            if self.ime_open {
                ctx.request_repaint_after(Duration::from_millis(60));
            }
        } else if self.ime_open {
            ctx.request_repaint_after(Duration::from_millis(60));
        }

        // Применение действий встроенной клавиатуры
        if let Some(target) = actions.toggle_kb {
            if self.show_soft_kb && self.kb_target == target {
                self.show_soft_kb = false;
            } else {
                self.kb_target = target;
                self.show_soft_kb = true;
                self.hide_native_ime();
            }
        }
        if actions.hide_kb {
            self.show_soft_kb = false;
        }
        if let Some(ch) = actions.kb_insert {
            let out = if self.kb_shift {
                self.kb_shift = false;
                ch.to_uppercase()
            } else {
                ch
            };
            match self.kb_target {
                KbTarget::Chat => self.draft.push_str(&out),
                KbTarget::Name => self.name_draft.push_str(&out),
            }
        }
        if actions.kb_backspace {
            match self.kb_target {
                KbTarget::Chat => {
                    self.draft.pop();
                }
                KbTarget::Name => {
                    self.name_draft.pop();
                }
            }
        }
        if actions.kb_toggle_shift {
            self.kb_shift = !self.kb_shift;
        }
        if let Some(page) = actions.kb_set_page {
            self.kb_page = page;
        }
        if let Some(target) = actions.request_system_ime {
            self.show_emoji_picker = false;
            self.open_native_ime(target);
            ctx.request_repaint_after(Duration::from_millis(60));
        }
        if actions.hide_system_ime {
            self.hide_native_ime();
        }

        // Навигация и остальные действия
        if let Some(chat_id) = actions.select_chat {
            if self.selected_chat != chat_id {
                if !self.draft.trim().is_empty() {
                    self.drafts.insert(self.selected_chat.clone(), self.draft.clone());
                } else {
                    self.drafts.remove(&self.selected_chat);
                }
                self.draft = self.drafts.get(&chat_id).cloned().unwrap_or_default();
                self.show_msg_search = false;
                self.msg_search.clear();
            }
            self.selected_chat = chat_id.clone();
            self.unread.remove(&chat_id);
            self.show_settings = false;
            self.mobile_in_chat = true;
            self.show_soft_kb = false;
            self.show_emoji_picker = false;
            self.msg_action_target = None;
            self.editing_msg = None;
            self.edit_draft.clear();
            self.kb_target = KbTarget::Chat;
            self.swipe_origin = None;
            if !is_mobile {
                self.focus_input = true;
            }
        }
        if actions.open_settings {
            if self.show_settings && !is_mobile {
                self.show_settings = false;
            } else {
                self.settings_return_to_chat = is_mobile && self.mobile_in_chat;
                self.show_settings = true;
                self.name_draft = self.settings.device_name.clone();
                self.show_soft_kb = false;
                self.kb_target = KbTarget::Name;
                self.swipe_origin = None;
                self.hide_native_ime();
            }
        }
        if actions.go_back {
            if !self.draft.trim().is_empty() {
                self.drafts.insert(self.selected_chat.clone(), self.draft.clone());
            } else {
                self.drafts.remove(&self.selected_chat);
            }
            self.show_soft_kb = false;
            self.show_emoji_picker = false;
            self.hide_native_ime();
            self.swipe_origin = None;
            if self.show_settings {
                self.show_settings = false;
                if is_mobile {
                    self.mobile_in_chat = self.settings_return_to_chat;
                }
            } else if is_mobile && self.mobile_in_chat {
                self.mobile_in_chat = false;
            }
        }
        if let Some(text) = actions.copy_text {
            ctx.output_mut(|o| o.copied_text = text);
            self.status_notice = Some((
                i18n::tr().copied_to_clipboard.clone(),
                false,
                Instant::now(),
            ));
        }
        if actions.save_name {
            self.save_name();
            if self.kb_target == KbTarget::Name {
                self.show_soft_kb = false;
            }
            self.hide_native_ime();
        }
        if actions.pick_avatar {
            self.start_avatar_picker(ctx);
        }
        if actions.clear_avatar {
            self.clear_my_avatar();
        }
        if actions.toggle_emoji_picker {
            self.show_emoji_picker = !self.show_emoji_picker;
            if self.show_emoji_picker {
                self.show_attach_panel = false;
                self.show_soft_kb = false;
                self.hide_native_ime();
            }
        }
        if actions.toggle_attach_panel {
            self.show_attach_panel = !self.show_attach_panel;
            if self.show_attach_panel {
                self.show_emoji_picker = false;
                self.show_soft_kb = false;
                self.hide_native_ime();
                self.gallery_selected.clear();
                self.picker_file_items = media::scan_local_files(&self.data_dir);
                if let Some(ime) = &self.native_ime {
                    let granted = ime.has_gallery_permission();
                    self.gallery_perm_granted = granted;
                    if granted {
                        self.gallery_loading = true;
                        ime.load_android_gallery();
                    } else if !self.gallery_perm_requested {
                        self.gallery_perm_requested = true;
                        ime.request_gallery_permission();
                    }
                } else {
                    self.gallery_perm_granted = true;
                    self.gallery_loading = false;
                    self.gallery_items = media::scan_local_media(&self.data_dir)
                        .into_iter()
                        .map(|e| GalleryItem {
                            uri: e.path.to_string_lossy().into_owned(),
                            kind: e.kind,
                            name: e.name,
                            _size_bytes: e.size_bytes,
                            duration: String::new(),
                            thumb_path: e.path,
                            is_android_uri: false,
                        })
                        .collect();
                }
            }
        }
        if actions.request_gallery_perm {
            if let Some(ime) = &self.native_ime {
                self.gallery_perm_requested = true;
                ime.request_gallery_permission();
            }
        }
        if actions.open_app_settings {
            if let Some(ime) = &self.native_ime {
                ime.open_app_settings();
            }
        }
        if actions.send_selected_gallery {
            let selected_indices = std::mem::take(&mut self.gallery_selected);
            self.show_attach_panel = false;
            if let Some(ime) = &self.native_ime {
                let mut spec = String::new();
                for idx in selected_indices {
                    if let Some(item) = self.gallery_items.get(idx) {
                        if item.is_android_uri {
                            spec.push_str(&item.uri);
                            spec.push('\t');
                            spec.push_str(&item.kind);
                            spec.push('\t');
                            spec.push_str(&item.name);
                            spec.push('\n');
                        }
                    }
                }
                if !spec.is_empty() {
                    ime.send_android_gallery_items(&spec);
                    ctx.request_repaint_after(Duration::from_millis(120));
                }
            } else {
                for idx in selected_indices {
                    if let Some(item) = self.gallery_items.get(idx).cloned() {
                        match media::prepare_desktop_media(&item.thumb_path) {
                            Ok((kind, filename, bytes)) => {
                                self.send_media_attachment(kind, filename, bytes);
                            }
                            Err(e) => {
                                self.status_notice = Some((e, true, Instant::now()));
                            }
                        }
                    }
                }
            }
        }
        if let Some(em) = actions.insert_emoji {
            if self.editing_msg.is_some() {
                self.edit_draft.push_str(&em);
            } else {
                self.draft.push_str(&em);
            }
        }
        if actions.check_update {
            self.start_update_check(ctx, true);
        }
        if actions.install_update {
            self.start_update_download(ctx);
        }
        if actions.dismiss_update_banner {
            self.update_banner_dismissed = true;
        }
        if actions.pick_media {
            self.show_emoji_picker = false;
            self.show_attach_panel = false;
            self.start_media_picker(ctx, false);
        }
        if actions.pick_file {
            self.show_emoji_picker = false;
            self.show_attach_panel = false;
            self.start_media_picker(ctx, true);
        }
        if let Some((path, generic_file)) = actions.send_local_attachment {
            self.show_attach_panel = false;
            let res = if generic_file {
                media::prepare_desktop_file(&path)
            } else {
                media::prepare_desktop_media(&path)
            };
            match res {
                Ok((kind, filename, bytes)) => {
                    self.send_media_attachment(kind, filename, bytes);
                }
                Err(e) => {
                    self.status_notice = Some((e, true, Instant::now()));
                }
            }
        }
        if let Some((cid, reply)) = actions.start_reply {
            self.replying_to = Some((cid, reply));
            if !is_mobile {
                self.focus_input = true;
            }
        }
        if actions.cancel_reply {
            self.replying_to = None;
        }
        if actions.toggle_msg_search {
            self.show_msg_search = !self.show_msg_search;
            if self.show_msg_search {
                self.focus_msg_search = true;
                ctx.request_repaint();
            } else {
                self.msg_search.clear();
                self.focus_msg_search = false;
                self.hide_native_ime();
            }
        }
        if let Some(att) = actions.open_media_viewer {
            self.media_viewer = Some(att);
        }
        if let Some(att) = actions.open_external_media {
            self.open_external_media_attachment(&att);
        }
        if actions.close_media_viewer {
            self.media_viewer = None;
        }
        if let Some(pref) = actions.set_language {
            self.settings.language = pref;
            self.settings.save(&self.settings_path);
            let sys_lang = i18n::detect_system_language();
            i18n::set_active_language(pref.resolve(sys_lang));
            ctx.request_repaint();
        }
        if let Some(theme) = actions.set_theme {
            self.settings.theme = theme;
            self.settings.save(&self.settings_path);
            self.apply_visuals(ctx);
        }
        if let Some(accent) = actions.set_accent {
            self.settings.accent = accent;
            self.settings.save(&self.settings_path);
            self.apply_visuals(ctx);
        }
        if actions.save_settings {
            self.settings.save(&self.settings_path);
            self.net.set_os_notify_prefs(
                self.settings.notifications_enabled && self.settings.os_notifications,
                self.settings.notification_preview,
            );
        }
        if actions.clear_history {
            self.messages.clear();
            self.unread.clear();
            self.peers.retain(|_, p| p.online);
            self.history_dirty = true;
            self.status_notice =
                Some((i18n::tr().history_cleared.clone(), false, Instant::now()));
        }
        if actions.test_notification {
            let s = i18n::tr();
            self.toast = Some(NotificationToast {
                chat_id: self.selected_chat.clone(),
                title: s.test_notify_title.clone(),
                body: if self.settings.notification_preview {
                    s.test_notify_body.clone()
                } else {
                    s.new_message.clone()
                },
                shown_at: Instant::now(),
            });
            if self.settings.notifications_enabled && self.settings.os_notifications {
                let test_title = &s.test_notify_title;
                let test_body = &s.test_notify_body;
                if let Some(cb) = &self.os_notify_callback {
                    cb(test_title, test_body);
                } else {
                    send_os_notification(test_title, test_body);
                }
            }
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        if let Some(chat_id) = actions.toast_open_chat {
            self.selected_chat = chat_id.clone();
            self.unread.remove(&chat_id);
            self.show_settings = false;
            self.mobile_in_chat = true;
            self.toast = None;
        }
        if actions.toast_dismiss {
            self.toast = None;
        }
        if actions.do_connect {
            let addr = std::mem::take(&mut self.manual_addr);
            if !addr.trim().is_empty() {
                self.net.connect_manual(addr);
            }
        }
        if actions.do_send {
            if let Some((cid, mid)) = self.editing_msg.take() {
                let new_text = std::mem::take(&mut self.edit_draft);
                self.apply_edit_local_and_send(cid, mid, new_text);
                if !is_mobile {
                    self.focus_input = true;
                }
            } else {
                self.send_current_draft(is_mobile);
            }
        }
        if let Some((msg_id, text, outgoing)) = actions.open_msg_actions {
            self.msg_action_target =
                Some((self.selected_chat.clone(), msg_id, text, outgoing));
        }
        if actions.close_msg_actions {
            self.msg_action_target = None;
        }
        if let Some((cid, mid, text)) = actions.start_edit_msg {
            self.msg_action_target = None;
            self.editing_msg = Some((cid, mid));
            self.edit_draft = text;
            if is_mobile && self.native_ime.is_some() {
                self.show_soft_kb = false;
                self.open_native_ime(NativeImeTarget::Edit);
            } else {
                self.focus_input = true;
            }
        }
        if actions.cancel_edit_msg {
            self.editing_msg = None;
            self.edit_draft.clear();
        }
        if let Some((cid, mid)) = actions.delete_msg {
            self.msg_action_target = None;
            if self
                .editing_msg
                .as_ref()
                .map(|(c, m)| c == &cid && *m == mid)
                .unwrap_or(false)
            {
                self.editing_msg = None;
                self.edit_draft.clear();
            }
            self.apply_delete_local_and_send(cid, mid);
        }
        if let Some((cid, mid, emoji)) = actions.toggle_reaction {
            self.msg_action_target = None;
            self.toggle_reaction_local_and_send(cid, mid, emoji);
        }

        if self.history_dirty {
            self.save_history();
            self.history_dirty = false;
        }
    }
}

fn draw_onscreen_keyboard(
    ui: &mut egui::Ui,
    pal: Palette,
    page: KbPage,
    shift: bool,
    submit_label: &str,
    actions: &mut UiActions,
    is_name_target: bool,
) {
    let gap = 3.0_f32;
    let key_h = 36.0_f32;
    let total_w = ui.available_width();

    let key_btn = |ui: &mut egui::Ui, label: &str, w: f32, bg: egui::Color32, fg: egui::Color32| {
        ui.add_sized(
            [w, key_h],
            egui::Button::new(egui::RichText::new(label).size(14.0).color(fg))
                .fill(bg)
                .stroke(egui::Stroke::new(1.0_f32, pal.divider))
                .rounding(egui::Rounding::same(6.0)),
        )
        .clicked()
    };

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(gap, gap);

        let (row0, row1, row2): (&[&str], &[&str], &[&str]) = match page {
            KbPage::Ru => (
                &["й", "ц", "у", "к", "е", "н", "г", "ш", "щ", "з", "х", "ъ"],
                &["ф", "ы", "в", "а", "п", "р", "о", "л", "д", "ж", "э"],
                &["я", "ч", "с", "м", "и", "т", "ь", "б", "ю"],
            ),
            KbPage::En => (
                &["q", "w", "e", "r", "t", "y", "u", "i", "o", "p"],
                &["a", "s", "d", "f", "g", "h", "j", "k", "l"],
                &["z", "x", "c", "v", "b", "n", "m"],
            ),
            KbPage::Num => (
                &["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"],
                &["-", "/", ":", ";", "(", ")", "!", "?", "@", "\""],
                &["+", "=", "_", "#", "%", "*", ",", "."],
            ),
        };

        // Ряд 0
        ui.horizontal(|ui| {
            let w = ((total_w - gap * (row0.len() as f32 - 1.0)) / row0.len() as f32).max(16.0);
            for &k in row0 {
                let shown = if shift && page != KbPage::Num {
                    k.to_uppercase()
                } else {
                    k.to_owned()
                };
                if key_btn(ui, &shown, w, pal.bg_input, pal.text) {
                    actions.kb_insert = Some(k.to_owned());
                }
            }
        });

        // Ряд 1
        ui.horizontal(|ui| {
            let w = ((total_w - gap * (row1.len() as f32 - 1.0)) / row1.len() as f32).max(18.0);
            for &k in row1 {
                let shown = if shift && page != KbPage::Num {
                    k.to_uppercase()
                } else {
                    k.to_owned()
                };
                if key_btn(ui, &shown, w, pal.bg_input, pal.text) {
                    actions.kb_insert = Some(k.to_owned());
                }
            }
        });

        // Ряд 2
        ui.horizontal(|ui| {
            let special_w = 38.0_f32;
            let count = row2.len() as f32;
            let has_shift = page != KbPage::Num;
            let used = if has_shift {
                special_w * 2.0 + gap * (count + 1.0)
            } else {
                special_w + gap * count
            };
            let w = ((total_w - used) / count).max(18.0);

            if has_shift {
                let s_bg = if shift { pal.accent } else { pal.bg_hover };
                let s_fg = if shift { egui::Color32::WHITE } else { pal.text };
                if key_btn(ui, "↑", special_w, s_bg, s_fg) {
                    actions.kb_toggle_shift = true;
                }
            }
            for &k in row2 {
                let shown = if shift && page != KbPage::Num {
                    k.to_uppercase()
                } else {
                    k.to_owned()
                };
                if key_btn(ui, &shown, w, pal.bg_input, pal.text) {
                    actions.kb_insert = Some(k.to_owned());
                }
            }
            if key_btn(ui, "←", special_w, pal.bg_hover, pal.text) {
                actions.kb_backspace = true;
            }
        });

        // Нижний ряд управления
        ui.horizontal(|ui| {
            let small_w = 42.0_f32;
            let submit_w = 56.0_f32;
            let extra_w = 30.0_f32;
            match page {
                KbPage::Ru => {
                    if key_btn(ui, "123", small_w, pal.bg_hover, pal.text) {
                        actions.kb_set_page = Some(KbPage::Num);
                    }
                    if key_btn(ui, "EN", 36.0_f32, pal.bg_hover, pal.text) {
                        actions.kb_set_page = Some(KbPage::En);
                    }
                    let space_w = (total_w - small_w - 36.0 - extra_w * 3.0 - submit_w - gap * 6.0)
                        .max(48.0);
                    if key_btn(ui, &i18n::tr().kb_space, space_w, pal.bg_input, pal.text_muted) {
                        actions.kb_insert = Some(" ".to_owned());
                    }
                    let yo_shown = if shift { "Ё" } else { "ё" };
                    if key_btn(ui, yo_shown, extra_w, pal.bg_input, pal.text) {
                        actions.kb_insert = Some("ё".to_owned());
                    }
                    if key_btn(ui, ",", extra_w, pal.bg_input, pal.text) {
                        actions.kb_insert = Some(",".to_owned());
                    }
                    if key_btn(ui, ".", extra_w, pal.bg_input, pal.text) {
                        actions.kb_insert = Some(".".to_owned());
                    }
                }
                KbPage::En => {
                    if key_btn(ui, "123", small_w, pal.bg_hover, pal.text) {
                        actions.kb_set_page = Some(KbPage::Num);
                    }
                    if key_btn(ui, "RU", 36.0_f32, pal.bg_hover, pal.text) {
                        actions.kb_set_page = Some(KbPage::Ru);
                    }
                    let space_w = (total_w - small_w - 36.0 - extra_w * 3.0 - submit_w - gap * 6.0)
                        .max(48.0);
                    if key_btn(ui, "Space", space_w, pal.bg_input, pal.text_muted) {
                        actions.kb_insert = Some(" ".to_owned());
                    }
                    if key_btn(ui, ",", extra_w, pal.bg_input, pal.text) {
                        actions.kb_insert = Some(",".to_owned());
                    }
                    if key_btn(ui, ".", extra_w, pal.bg_input, pal.text) {
                        actions.kb_insert = Some(".".to_owned());
                    }
                    if key_btn(ui, "?", extra_w, pal.bg_input, pal.text) {
                        actions.kb_insert = Some("?".to_owned());
                    }
                }
                KbPage::Num => {
                    if key_btn(ui, "RU", 36.0_f32, pal.bg_hover, pal.text) {
                        actions.kb_set_page = Some(KbPage::Ru);
                    }
                    if key_btn(ui, "EN", 36.0_f32, pal.bg_hover, pal.text) {
                        actions.kb_set_page = Some(KbPage::En);
                    }
                    let s = i18n::tr();
                    let hide_w = 60.0_f32;
                    let space_w =
                        (total_w - 72.0 - hide_w - submit_w - gap * 4.0).max(48.0);
                    if key_btn(ui, &s.kb_space, space_w, pal.bg_input, pal.text_muted) {
                        actions.kb_insert = Some(" ".to_owned());
                    }
                    if key_btn(ui, &s.kb_hide, hide_w, pal.bg_hover, pal.text_muted) {
                        actions.hide_kb = true;
                    }
                }
            }

            if key_btn(ui, submit_label, submit_w, pal.accent, egui::Color32::WHITE) {
                if is_name_target {
                    actions.save_name = true;
                } else {
                    actions.do_send = true;
                }
            }
        });
    });
}

fn settings_card(
    ui: &mut egui::Ui,
    pal: Palette,
    title: &str,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    egui::Frame::none()
        .fill(pal.bg_panel)
        .stroke(egui::Stroke::new(1.0_f32, pal.divider))
        .rounding(egui::Rounding::same(12.0))
        .inner_margin(egui::Margin::symmetric(14.0, 12.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new(title)
                    .size(14.5)
                    .strong()
                    .color(pal.text),
            );
            ui.add_space(6.0);
            add_contents(ui);
        });
}

fn draw_chat_row(
    ui: &mut egui::Ui,
    pal: Palette,
    is_mobile: bool,
    title: &str,
    preview: &str,
    time: &str,
    initial: &str,
    avatar_col: egui::Color32,
    online: bool,
    selected: bool,
    unread: usize,
    avatar_tex: Option<egui::TextureId>,
) -> bool {
    let row_h = if is_mobile { 68.0 } else { 60.0 };
    let av_r = if is_mobile { 23.0 } else { 21.0 };
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), row_h), egui::Sense::click());
    let bg = if selected {
        pal.bg_selected
    } else if resp.hovered() {
        pal.bg_hover
    } else {
        egui::Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, egui::Rounding::ZERO, bg);

    let av_center = egui::pos2(rect.left() + av_r + 11.0, rect.center().y);
    paint_avatar(
        ui.painter(),
        av_center,
        av_r,
        avatar_col,
        initial,
        online,
        pal,
        avatar_tex,
    );

    let text_left = rect.left() + av_r * 2.0 + 21.0;
    let right_pad = rect.right() - 12.0;
    let title_col = if selected {
        egui::Color32::WHITE
    } else {
        pal.text
    };
    let sub_col = if selected {
        pal.text_on_selected_muted
    } else {
        pal.text_muted
    };

    if !time.is_empty() {
        ui.painter().text(
            egui::pos2(right_pad, rect.top() + row_h * 0.32),
            egui::Align2::RIGHT_CENTER,
            time,
            egui::FontId::proportional(11.0),
            sub_col,
        );
    }

    let max_title = truncate_chars(title, 20);
    ui.painter().text(
        egui::pos2(text_left, rect.top() + row_h * 0.33),
        egui::Align2::LEFT_CENTER,
        max_title,
        egui::FontId::proportional(if is_mobile { 15.0 } else { 14.0 }),
        title_col,
    );

    ui.painter().text(
        egui::pos2(text_left, rect.top() + row_h * 0.67),
        egui::Align2::LEFT_CENTER,
        preview,
        egui::FontId::proportional(if is_mobile { 13.0 } else { 12.0 }),
        sub_col,
    );

    if unread > 0 {
        let badge_text = if unread > 99 {
            "99+".to_owned()
        } else {
            unread.to_string()
        };
        let badge_center = egui::pos2(right_pad - 10.0, rect.top() + row_h * 0.67);
        let badge_col = if selected {
            egui::Color32::WHITE
        } else {
            pal.accent
        };
        let num_col = if selected {
            pal.accent
        } else {
            egui::Color32::WHITE
        };
        ui.painter().circle_filled(badge_center, 9.5, badge_col);
        ui.painter().text(
            badge_center,
            egui::Align2::CENTER_CENTER,
            badge_text,
            egui::FontId::proportional(10.5),
            num_col,
        );
    }

    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

enum BubbleEvent {
    Copy(String),
    OpenActions,
    ToggleReaction(String),
    Edit,
    Delete,
    Reply,
    OpenMedia(MediaAttachment),
    OpenExternalMedia(MediaAttachment),
}

fn draw_message_bubble(
    ui: &mut egui::Ui,
    pal: Palette,
    is_mobile: bool,
    msg: &ChatMessage,
    my_id: &str,
    is_group: bool,
    idx: usize,
    emoji_atlas: &mut EmojiAtlas,
    sender_avatar: Option<egui::TextureId>,
    media_cache: &mut MediaCache,
    data_dir: &Option<PathBuf>,
) -> Option<BubbleEvent> {
    let show_sender_av = is_group && !msg.outgoing;
    let av_r = 13.0_f32;
    let av_gutter = if show_sender_av { av_r * 2.0 + 8.0 } else { 0.0 };
    let ratio = if is_mobile { 0.80 } else { 0.72 };
    let max_text_w = (ui.available_width() * ratio - av_gutter).max(120.0) - 24.0;
    let pad_x = 12.0;
    let pad_y = 7.0;
    let font_size = if is_mobile { 15.0 } else { 14.0 };

    let sender_galley = if is_group && !msg.outgoing {
        Some(ui.painter().layout(
            msg.sender_name.clone(),
            egui::FontId::proportional(12.0),
            avatar_color(&msg.sender_id),
            max_text_w,
        ))
    } else {
        None
    };

    // Optional reply quote block
    let reply_galleys = msg.reply_to.as_ref().map(|r| {
        let rw = (max_text_w - 14.0).max(80.0);
        let g_name = ui.painter().layout(
            r.sender_name.clone(),
            egui::FontId::proportional(11.0),
            pal.accent,
            rw,
        );
        let g_prev = ui.painter().layout(
            truncate_chars(&r.preview, 60),
            egui::FontId::proportional(11.5),
            pal.text_muted,
            rw,
        );
        (g_name, g_prev)
    });

    // Optional media preview (image / animated GIF / video card)
    let media_tex = msg.media.as_ref().and_then(|att| {
        if att.kind == "video" {
            None
        } else {
            media_cache.get_texture(ui.ctx(), data_dir, att)
        }
    });
    let (media_w, media_h) = if let Some(att) = &msg.media {
        if att.kind == "video" || att.kind == "file" {
            (max_text_w.min(235.0), 54.0_f32)
        } else if let Some((_, [tw, th])) = media_tex {
            let max_mw = max_text_w.min(230.0);
            let max_mh = 230.0_f32;
            let scale = (max_mw / tw.max(1.0)).min(max_mh / th.max(1.0)).min(1.0);
            ((tw * scale).max(60.0), (th * scale).max(60.0))
        } else {
            (max_text_w.min(200.0), 46.0_f32)
        }
    } else {
        (0.0, 0.0)
    };
    let media_total_h = if media_h > 0.0 { media_h + 6.0 } else { 0.0 };

    let has_text = !msg.text.is_empty();
    let has_emoji = has_text && crate::emoji::contains_known_emoji(&msg.text);
    let msg_galley = if has_text && !has_emoji {
        Some(ui.painter().layout(
            msg.text.clone(),
            egui::FontId::proportional(font_size),
            pal.text,
            max_text_w,
        ))
    } else {
        None
    };
    let emoji_layout = if has_emoji {
        Some(emoji_atlas.layout_message(ui, &msg.text, font_size, pal.text, max_text_w))
    } else {
        None
    };

    let s = i18n::tr();
    let meta_str = if msg.failed {
        format!("{}  !", msg.time)
    } else if msg.outgoing {
        let ticks = if msg.delivered { "✓✓" } else { "✓" };
        if msg.edited {
            i18n::fmt2(&s.edited_with_ticks_fmt, &msg.time, ticks)
        } else {
            format!("{} {}", msg.time, ticks)
        }
    } else if msg.edited {
        i18n::fmt1(&s.edited_fmt, &msg.time)
    } else {
        msg.time.clone()
    };
    let meta_col = if msg.failed {
        pal.danger
    } else if msg.outgoing {
        pal.time_out
    } else {
        pal.text_muted
    };
    let time_galley = ui.painter().layout(
        meta_str,
        egui::FontId::proportional(10.5),
        meta_col,
        max_text_w,
    );

    let sender_w = sender_galley.as_ref().map(|g| g.size().x).unwrap_or(0.0);
    let sender_h = sender_galley
        .as_ref()
        .map(|g| g.size().y + 2.0)
        .unwrap_or(0.0);
    let (reply_w, reply_h) = if let Some((ref gn, ref gp)) = reply_galleys {
        (gn.size().x.max(gp.size().x) + 14.0, gn.size().y + gp.size().y + 8.0)
    } else {
        (0.0, 0.0)
    };
    let (msg_w, msg_h) = if let Some(ref g) = msg_galley {
        (g.size().x, g.size().y)
    } else if let Some(ref el) = emoji_layout {
        (el.size.x, el.size.y)
    } else {
        (0.0, 0.0)
    };
    let content_w = msg_w
        .max(sender_w)
        .max(reply_w)
        .max(media_w)
        .max(time_galley.size().x);

    let bubble_w = content_w + pad_x * 2.0 + 3.0;
    let bubble_h = pad_y
        + sender_h
        + reply_h
        + media_total_h
        + msg_h
        + 3.0
        + time_galley.size().y
        + pad_y;

    let (row_rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), bubble_h + 2.0),
        egui::Sense::hover(),
    );

    let left = if msg.outgoing {
        row_rect.right() - bubble_w - 14.0
    } else {
        row_rect.left() + 14.0 + av_gutter
    };
    let anim_dur = 0.25_f32;
    let age = msg.created_at.elapsed().as_secs_f32();
    let ease = if age < anim_dur {
        ui.ctx().request_repaint();
        let t = (age / anim_dur).clamp(0.0, 1.0);
        1.0 - (1.0 - t).powi(3)
    } else {
        1.0
    };
    let offset_y = (1.0 - ease) * 10.0;
    let offset_x = if msg.outgoing {
        (1.0 - ease) * 12.0
    } else {
        -(1.0 - ease) * 12.0
    };

    let swipe_id = ui.id().with(("msg_swipe", idx, msg.msg_id));
    // Stored as (active, origin_pos, current_dx)
    let (mut sw_active, mut sw_origin, mut sw_dx): (bool, egui::Pos2, f32) =
        ui.data(|d| d.get_temp(swipe_id)).unwrap_or((false, egui::Pos2::ZERO, 0.0));
    let mut swipe_reply_triggered = false;

    let ppp = ui.ctx().pixels_per_point().max(1.0);
    let snap_px = |v: f32| (v * ppp).round() / ppp;

    let base_bubble_rect = egui::Rect::from_min_size(
        egui::pos2(
            snap_px(left + offset_x),
            snap_px(row_rect.top() + 1.0 + offset_y),
        ),
        egui::vec2(snap_px(bubble_w), snap_px(bubble_h)),
    );

    // Swipe-to-Reply pointer tracking (works left or right, yields to vertical scroll)
    let (ptr_down, ptr_pos, ptr_released) = ui.input(|i| {
        (
            i.pointer.primary_down(),
            i.pointer.interact_pos(),
            i.pointer.primary_released(),
        )
    });
    if ptr_down {
        if let Some(pos) = ptr_pos {
            if !sw_active && base_bubble_rect.contains(pos) {
                sw_active = true;
                sw_origin = pos;
            }
            if sw_active {
                let raw_dx = pos.x - sw_origin.x;
                let raw_dy = pos.y - sw_origin.y;
                if raw_dx.abs() > 10.0 && raw_dx.abs() > raw_dy.abs() * 1.25 {
                    let sign = raw_dx.signum();
                    let mag = (raw_dx.abs() - 8.0).max(0.0);
                    // Soft resistance damping up to 62 px
                    let damped = (mag * 0.72).min(62.0);
                    sw_dx = sign * damped;
                    ui.ctx().request_repaint();
                } else if raw_dy.abs() > 16.0 && sw_dx.abs() < 8.0 {
                    // Vertical scrolling — cancel swipe
                    sw_active = false;
                    sw_dx = 0.0;
                }
            }
        }
    } else {
        if sw_active && ptr_released && sw_dx.abs() >= 40.0 {
            swipe_reply_triggered = true;
        }
        sw_active = false;
        if sw_dx.abs() > 0.5 {
            sw_dx *= 0.72;
            if sw_dx.abs() <= 0.8 {
                sw_dx = 0.0;
            }
            ui.ctx().request_repaint();
        } else {
            sw_dx = 0.0;
        }
    }
    ui.data_mut(|d| d.insert_temp(swipe_id, (sw_active, sw_origin, sw_dx)));

    let bubble_rect = egui::Rect::from_min_size(
        egui::pos2(
            snap_px(left + offset_x + sw_dx),
            snap_px(row_rect.top() + 1.0 + offset_y),
        ),
        egui::vec2(snap_px(bubble_w), snap_px(bubble_h)),
    );

    // Draw reply arrow indicator behind shifted bubble
    if sw_dx.abs() > 6.0 {
        let progress = (sw_dx.abs() / 42.0).clamp(0.0, 1.0);
        let ready = sw_dx.abs() >= 40.0;
        let icon_x = if sw_dx < 0.0 {
            (bubble_rect.right() + 20.0).min(row_rect.right() - 18.0)
        } else {
            (bubble_rect.left() - 20.0).max(row_rect.left() + 18.0)
        };
        let icon_c = egui::pos2(icon_x, bubble_rect.center().y);
        let r = 13.0 * (0.7 + 0.3 * progress);
        let bg_col = if ready {
            pal.accent
        } else {
            pal.bg_panel.gamma_multiply(progress)
        };
        ui.painter().circle_filled(icon_c, r, bg_col);
        ui.painter().text(
            icon_c,
            egui::Align2::CENTER_CENTER,
            "↩",
            egui::FontId::proportional(14.0),
            egui::Color32::WHITE.gamma_multiply(progress),
        );
    }

    if show_sender_av {
        let av_center = egui::pos2(
            row_rect.left() + 14.0 + av_r,
            bubble_rect.bottom() - av_r - 2.0,
        );
        let init = first_initial(&msg.sender_name);
        paint_avatar(
            ui.painter(),
            av_center,
            av_r,
            avatar_color(&msg.sender_id),
            &init,
            false,
            pal,
            sender_avatar,
        );
    }

    let rounding = if msg.outgoing {
        egui::Rounding {
            nw: 12.0,
            ne: 12.0,
            sw: 12.0,
            se: 3.0,
        }
    } else {
        egui::Rounding {
            nw: 12.0,
            ne: 12.0,
            sw: 3.0,
            se: 12.0,
        }
    };
    let fill = if msg.outgoing {
        pal.bubble_out
    } else {
        pal.bubble_in
    }
    .gamma_multiply(ease);
    ui.painter().rect_filled(bubble_rect, rounding, fill);

    let mut y = bubble_rect.top() + pad_y;
    if let Some(sg) = sender_galley {
        let sg_col = avatar_color(&msg.sender_id).gamma_multiply(ease);
        ui.painter()
            .galley(egui::pos2(bubble_rect.left() + pad_x, y), sg, sg_col);
        y += sender_h;
    }

    if let Some((gn, gp)) = reply_galleys {
        let q_rect = egui::Rect::from_min_size(
            egui::pos2(bubble_rect.left() + pad_x, y),
            egui::vec2(content_w, reply_h - 4.0),
        );
        ui.painter().rect_filled(
            q_rect,
            egui::Rounding::same(6.0),
            egui::Color32::from_black_alpha(30).gamma_multiply(ease),
        );
        let bar = egui::Rect::from_min_size(q_rect.min, egui::vec2(3.0, q_rect.height()));
        ui.painter()
            .rect_filled(bar, egui::Rounding::same(1.5), pal.accent.gamma_multiply(ease));
        ui.painter().galley(
            egui::pos2(q_rect.left() + 8.0, q_rect.top() + 2.0),
            gn,
            pal.accent.gamma_multiply(ease),
        );
        let gn_h = q_rect.height() * 0.45;
        ui.painter().galley(
            egui::pos2(q_rect.left() + 8.0, q_rect.top() + 2.0 + gn_h),
            gp,
            pal.text_muted.gamma_multiply(ease),
        );
        y += reply_h;
    }

    let mut media_rect_opt: Option<egui::Rect> = None;
    if let Some(att) = &msg.media {
        let m_rect = egui::Rect::from_min_size(
            egui::pos2(bubble_rect.left() + pad_x, y),
            egui::vec2(media_w, media_h),
        );
        media_rect_opt = Some(m_rect);
        if let Some((tex_id, _)) = media_tex {
            ui.painter().image(
                tex_id,
                m_rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE.gamma_multiply(ease),
            );
            if att.kind == "gif" {
                let badge = egui::Rect::from_min_size(
                    egui::pos2(m_rect.left() + 6.0, m_rect.top() + 6.0),
                    egui::vec2(32.0, 18.0),
                );
                ui.painter().rect_filled(
                    badge,
                    egui::Rounding::same(5.0),
                    egui::Color32::from_black_alpha(160),
                );
                ui.painter().text(
                    badge.center(),
                    egui::Align2::CENTER_CENTER,
                    "GIF",
                    egui::FontId::proportional(10.5),
                    egui::Color32::WHITE,
                );
            }
        } else if att.kind == "file" {
            // Generic file card with colored extension badge
            let (badge_txt, badge_col) = media::file_badge(&att.filename);
            ui.painter().rect_filled(
                m_rect,
                egui::Rounding::same(10.0),
                egui::Color32::from_black_alpha(42).gamma_multiply(ease),
            );
            let badge_r = egui::Rect::from_min_size(
                egui::pos2(m_rect.left() + 8.0, m_rect.top() + 10.0),
                egui::vec2(38.0, 34.0),
            );
            ui.painter().rect_filled(
                badge_r,
                egui::Rounding::same(8.0),
                badge_col.gamma_multiply(ease),
            );
            ui.painter().text(
                badge_r.center(),
                egui::Align2::CENTER_CENTER,
                badge_txt,
                egui::FontId::proportional(10.5),
                egui::Color32::WHITE.gamma_multiply(ease),
            );
            ui.painter().text(
                egui::pos2(m_rect.left() + 54.0, m_rect.top() + 16.0),
                egui::Align2::LEFT_CENTER,
                truncate_chars(&att.filename, 20),
                egui::FontId::proportional(12.5),
                pal.text.gamma_multiply(ease),
            );
            let sub = format!("{} · {}", media::format_size(att.size_bytes), badge_txt);
            ui.painter().text(
                egui::pos2(m_rect.left() + 54.0, m_rect.top() + 36.0),
                egui::Align2::LEFT_CENTER,
                sub,
                egui::FontId::proportional(11.0),
                pal.text_muted.gamma_multiply(ease),
            );
        } else {
            // Video card or missing media placeholder
            ui.painter().rect_filled(
                m_rect,
                egui::Rounding::same(10.0),
                egui::Color32::from_black_alpha(42).gamma_multiply(ease),
            );
            let play_c = egui::pos2(m_rect.left() + 24.0, m_rect.center().y);
            ui.painter()
                .circle_filled(play_c, 16.0, pal.accent.gamma_multiply(ease));
            let play_tri = vec![
                egui::pos2(play_c.x - 4.0, play_c.y - 6.0),
                egui::pos2(play_c.x + 7.0, play_c.y),
                egui::pos2(play_c.x - 4.0, play_c.y + 6.0),
            ];
            ui.painter()
                .add(egui::Shape::convex_polygon(play_tri, egui::Color32::WHITE, egui::Stroke::NONE));
            ui.painter().text(
                egui::pos2(m_rect.left() + 48.0, m_rect.top() + 14.0),
                egui::Align2::LEFT_CENTER,
                truncate_chars(&att.filename, 20),
                egui::FontId::proportional(12.5),
                pal.text.gamma_multiply(ease),
            );
            let sub = format!(
                "{} · {}",
                if att.kind == "video" {
                    s.media_video.as_str()
                } else {
                    s.media_file.as_str()
                },
                media::format_size(att.size_bytes)
            );
            ui.painter().text(
                egui::pos2(m_rect.left() + 48.0, m_rect.top() + 34.0),
                egui::Align2::LEFT_CENTER,
                sub,
                egui::FontId::proportional(11.0),
                pal.text_muted.gamma_multiply(ease),
            );
        }
        y += media_total_h;
    }

    if let Some(g) = msg_galley {
        ui.painter().galley(
            egui::pos2(bubble_rect.left() + pad_x, y),
            g,
            pal.text.gamma_multiply(ease),
        );
    } else if let Some(ref el) = emoji_layout {
        EmojiAtlas::paint_laid_out(
            ui.painter(),
            el,
            egui::pos2(bubble_rect.left() + pad_x, y),
            pal.text.gamma_multiply(ease),
            egui::Color32::WHITE.gamma_multiply(ease),
        );
    }
    y += msg_h + 3.0;

    let time_x = bubble_rect.right() - pad_x - time_galley.size().x;
    ui.painter()
        .galley(egui::pos2(time_x, y), time_galley, meta_col.gamma_multiply(ease));

    let mut event = if swipe_reply_triggered {
        Some(BubbleEvent::Reply)
    } else {
        None
    };
    if let (Some(att), Some(m_rect)) = (&msg.media, media_rect_opt) {
        let m_resp = ui.interact(
            m_rect,
            ui.id().with(("media", idx, msg.msg_id)),
            egui::Sense::click(),
        );
        if m_resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            if att.kind == "video" || att.kind == "file" {
                event = Some(BubbleEvent::OpenExternalMedia(att.clone()));
            } else {
                event = Some(BubbleEvent::OpenMedia(att.clone()));
            }
        }
    }

    let resp = ui.interact(
        bubble_rect,
        ui.id().with(("msg", idx, msg.msg_id)),
        egui::Sense::click(),
    );
    // Long-press (зажатие ~380 мс) открывает меню действий (реакции, копировать, ответить, изменить)
    let lp_id = ui.id().with(("msg_lp", idx, msg.msg_id));
    if resp.is_pointer_button_down_on() {
        let cur_pos = ui.input(|i| i.pointer.interact_pos());
        let state: Option<(Instant, egui::Pos2, bool)> = ui.data(|d| d.get_temp(lp_id));
        match (state, cur_pos) {
            (None, Some(pos)) => {
                ui.data_mut(|d| d.insert_temp(lp_id, (Instant::now(), pos, false)));
                ui.ctx().request_repaint_after(Duration::from_millis(40));
            }
            (Some((started, origin, fired)), Some(pos)) => {
                if !fired {
                    if pos.distance(origin) > 12.0 {
                        // Пользователь скроллит — отменяем зажатие
                        ui.data_mut(|d| d.insert_temp(lp_id, (started, origin, true)));
                    } else if started.elapsed() >= Duration::from_millis(380) {
                        ui.data_mut(|d| d.insert_temp(lp_id, (started, origin, true)));
                        if event.is_none() {
                            event = Some(BubbleEvent::OpenActions);
                        }
                    } else {
                        ui.ctx().request_repaint_after(Duration::from_millis(40));
                    }
                }
            }
            _ => {}
        }
    } else {
        ui.data_mut(|d| d.remove::<(Instant, egui::Pos2, bool)>(lp_id));
    }
    resp.context_menu(|ui| {
        ui.horizontal(|ui| {
            for &emoji in REACTION_EMOJIS {
                let (r, eresp) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::click());
                if eresp.hovered() {
                    ui.painter().rect_filled(r, egui::Rounding::same(6.0), pal.bg_hover);
                }
                if let Some(tid) = emoji_atlas.texture_for(ui.ctx(), emoji) {
                    let ir = egui::Rect::from_center_size(r.center(), egui::vec2(20.0, 20.0));
                    ui.painter().image(
                        tid,
                        ir,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::WHITE,
                    );
                } else {
                    ui.painter().text(
                        r.center(),
                        egui::Align2::CENTER_CENTER,
                        emoji,
                        egui::FontId::proportional(15.0),
                        pal.text,
                    );
                }
                if eresp.clicked() {
                    event = Some(BubbleEvent::ToggleReaction(emoji.to_owned()));
                    ui.close_menu();
                }
            }
        });
        let s = i18n::tr();
        ui.separator();
        if ui.button(&s.action_reply).clicked() {
            event = Some(BubbleEvent::Reply);
            ui.close_menu();
        }
        if !msg.text.is_empty() && ui.button(&s.action_copy_text).clicked() {
            event = Some(BubbleEvent::Copy(msg.text.clone()));
            ui.close_menu();
        }
        if let Some(att) = &msg.media {
            if ui.button(&s.action_open_media).clicked() {
                event = Some(BubbleEvent::OpenExternalMedia(att.clone()));
                ui.close_menu();
            }
        }
        if msg.outgoing {
            if !msg.text.is_empty() && ui.button(&s.action_edit).clicked() {
                event = Some(BubbleEvent::Edit);
                ui.close_menu();
            }
            if ui
                .button(egui::RichText::new(&s.action_delete).color(pal.danger))
                .clicked()
            {
                event = Some(BubbleEvent::Delete);
                ui.close_menu();
            }
        }
    });

    // Реакции под пузырём сообщения
    if !msg.reactions.is_empty() {
        let mut keys: Vec<&String> = msg.reactions.keys().collect();
        keys.sort();
        let layout = if msg.outgoing {
            egui::Layout::right_to_left(egui::Align::Center)
        } else {
            egui::Layout::left_to_right(egui::Align::Center)
        };
        ui.horizontal(|ui| {
            ui.with_layout(layout, |ui| {
                ui.add_space(14.0 + if msg.outgoing { 0.0 } else { av_gutter });
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 2.0);
                for emoji in keys {
                    if let Some(users) = msg.reactions.get(emoji) {
                        if users.is_empty() {
                            continue;
                        }
                        let mine = users.iter().any(|u| u == my_id);
                        let bg = if mine { pal.accent } else { pal.bg_panel };
                        let fg = if mine { egui::Color32::WHITE } else { pal.text };
                        let pill_w = if users.len() > 1 { 42.0 } else { 28.0 };
                        let (pr, presp) = ui.allocate_exact_size(
                            egui::vec2(pill_w, 22.0),
                            egui::Sense::click(),
                        );
                        ui.painter().rect(
                            pr,
                            egui::Rounding::same(10.0),
                            bg,
                            egui::Stroke::new(1.0_f32, pal.divider),
                        );
                        if let Some(tid) = emoji_atlas.texture_for(ui.ctx(), emoji) {
                            let cx = if users.len() > 1 {
                                pr.left() + 13.0
                            } else {
                                pr.center().x
                            };
                            let ir = egui::Rect::from_center_size(
                                egui::pos2(cx, pr.center().y),
                                egui::vec2(15.0, 15.0),
                            );
                            ui.painter().image(
                                tid,
                                ir,
                                egui::Rect::from_min_max(
                                    egui::pos2(0.0, 0.0),
                                    egui::pos2(1.0, 1.0),
                                ),
                                egui::Color32::WHITE,
                            );
                            if users.len() > 1 {
                                ui.painter().text(
                                    egui::pos2(pr.right() - 10.0, pr.center().y),
                                    egui::Align2::CENTER_CENTER,
                                    users.len().to_string(),
                                    egui::FontId::proportional(11.5),
                                    fg,
                                );
                            }
                        } else {
                            let label = if users.len() > 1 {
                                format!("{} {}", emoji, users.len())
                            } else {
                                emoji.clone()
                            };
                            ui.painter().text(
                                pr.center(),
                                egui::Align2::CENTER_CENTER,
                                label,
                                egui::FontId::proportional(12.0),
                                fg,
                            );
                        }
                        if presp
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            event = Some(BubbleEvent::ToggleReaction(emoji.clone()));
                        }
                    }
                }
            });
        });
    }

    event
}

fn paint_avatar(
    painter: &egui::Painter,
    center: egui::Pos2,
    radius: f32,
    color: egui::Color32,
    initial: &str,
    online: bool,
    pal: Palette,
    texture: Option<egui::TextureId>,
) {
    if let Some(tex_id) = texture {
        let rect = egui::Rect::from_center_size(center, egui::vec2(radius * 2.0, radius * 2.0));
        painter.image(
            tex_id,
            rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    } else {
        painter.circle_filled(center, radius, color);
        painter.text(
            center,
            egui::Align2::CENTER_CENTER,
            initial,
            egui::FontId::proportional(radius * 0.9),
            egui::Color32::WHITE,
        );
    }
    if online {
        let dot = egui::pos2(center.x + radius * 0.68, center.y + radius * 0.68);
        painter.circle_filled(dot, radius * 0.30, pal.bg_panel);
        painter.circle_filled(dot, radius * 0.21, pal.online);
    }
}

fn is_newer_version(latest: &str, current: &str) -> bool {
    fn parse(s: &str) -> (u32, u32, u32) {
        let mut it = s
            .trim()
            .trim_start_matches('v')
            .split('.')
            .map(|p| p.parse::<u32>().unwrap_or(0));
        (
            it.next().unwrap_or(0),
            it.next().unwrap_or(0),
            it.next().unwrap_or(0),
        )
    }
    parse(latest) > parse(current)
}

fn compute_avatar_hash(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{:016x}", h)
}

fn sanitize_avatar_id(id: &str) -> String {
    id.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect()
}

fn process_avatar_bytes(raw: &[u8]) -> Option<(String, Vec<u8>)> {
    let img = image::load_from_memory(raw).ok()?;
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return None;
    }
    let side = w.min(h);
    let x = (w - side) / 2;
    let y = (h - side) / 2;
    let cropped = img.crop_imm(x, y, side, side);
    let resized = cropped.resize_exact(128, 128, image::imageops::FilterType::Lanczos3);
    let mut png_bytes = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut png_bytes);
    resized
        .write_to(&mut cursor, image::ImageOutputFormat::Png)
        .ok()?;
    let hash = compute_avatar_hash(&png_bytes);
    Some((hash, png_bytes))
}

fn load_circular_avatar_texture(
    ctx: &egui::Context,
    name: &str,
    png_bytes: &[u8],
) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(png_bytes).ok()?;
    let mut rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let r = cx.min(cy);
    for (x, y, px) in rgba.enumerate_pixels_mut() {
        let dx = x as f32 + 0.5 - cx;
        let dy = y as f32 + 0.5 - cy;
        let dist = (dx * dx + dy * dy).sqrt();
        if dist >= r {
            px[3] = 0;
        } else if dist > r - 1.2 {
            let k = ((r - dist) / 1.2).clamp(0.0, 1.0);
            px[3] = ((px[3] as f32) * k) as u8;
        }
    }
    let color_img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
    Some(ctx.load_texture(name, color_img, egui::TextureOptions::LINEAR))
}

fn paint_send_icon(painter: &egui::Painter, center: egui::Pos2, color: egui::Color32) {
    let points = vec![
        egui::pos2(center.x - 6.0, center.y - 6.5),
        egui::pos2(center.x + 8.0, center.y),
        egui::pos2(center.x - 6.0, center.y + 6.5),
        egui::pos2(center.x - 3.0, center.y),
    ];
    painter.add(egui::Shape::convex_polygon(points, color, egui::Stroke::NONE));
}

fn paint_kb_icon(painter: &egui::Painter, center: egui::Pos2, color: egui::Color32) {
    let rect = egui::Rect::from_center_size(center, egui::vec2(20.0, 14.0));
    painter.rect_stroke(
        rect,
        egui::Rounding::same(2.5),
        egui::Stroke::new(1.5_f32, color),
    );
    for col in 0..4 {
        let x = rect.left() + 4.0 + col as f32 * 4.0;
        painter.circle_filled(egui::pos2(x, rect.top() + 4.5), 1.1, color);
        painter.circle_filled(egui::pos2(x, rect.top() + 7.5), 1.1, color);
    }
    painter.line_segment(
        [
            egui::pos2(rect.left() + 4.5, rect.bottom() - 3.2),
            egui::pos2(rect.right() - 4.5, rect.bottom() - 3.2),
        ],
        egui::Stroke::new(1.4_f32, color),
    );
}

fn paint_divider(ui: &mut egui::Ui, color: egui::Color32) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().line_segment(
        [rect.left_center(), rect.right_center()],
        egui::Stroke::new(1.0_f32, color),
    );
}

fn avatar_color(id: &str) -> egui::Color32 {
    const COLORS: &[(u8, u8, u8)] = &[
        (225, 112, 118),
        (238, 162, 108),
        (166, 149, 231),
        (123, 200, 98),
        (101, 170, 221),
        (238, 122, 174),
        (110, 201, 203),
    ];
    let hash = id
        .bytes()
        .fold(0usize, |acc, b| acc.wrapping_mul(31).wrapping_add(b as usize));
    let (r, g, b) = COLORS[hash % COLORS.len()];
    egui::Color32::from_rgb(r, g, b)
}

fn mix(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    let ch = |x: u8, y: u8| -> u8 {
        (x as f32 + (y as f32 - x as f32) * t)
            .clamp(0.0, 255.0)
            .round() as u8
    };
    egui::Color32::from_rgb(ch(a.r(), b.r()), ch(a.g(), b.g()), ch(a.b(), b.b()))
}

fn lighten(c: egui::Color32, delta: u8) -> egui::Color32 {
    egui::Color32::from_rgb(
        c.r().saturating_add(delta),
        c.g().saturating_add(delta),
        c.b().saturating_add(delta),
    )
}

fn first_initial(name: &str) -> String {
    name.chars()
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "?".to_owned())
}

fn truncate_chars(s: &str, max: usize) -> String {
    let mut chars = s.chars();
    let out: String = chars.by_ref().take(max).collect();
    if chars.next().is_some() {
        format!("{}…", out)
    } else {
        out
    }
}

fn now_hhmm() -> String {
    Local::now().format("%H:%M").to_string()
}

fn install_system_font(ctx: &egui::Context) {
    ctx.tessellation_options_mut(|o| {
        o.round_text_to_pixels = true;
    });
    let mut fonts = egui::FontDefinitions::default();
    let zero_tweak = egui::FontTweak {
        scale: 1.0,
        y_offset_factor: 0.0,
        y_offset: 0.0,
        baseline_offset_factor: 0.0,
    };
    fonts.font_data.insert(
        "langram_sans".to_owned(),
        egui::FontData::from_static(include_bytes!(
            "../assets/fonts/Roboto-Regular.ttf"
        ))
        .tweak(zero_tweak),
    );
    fonts.font_data.insert(
        "langram_cjk".to_owned(),
        egui::FontData::from_static(include_bytes!(
            "../assets/fonts/DroidSansFallbackFull.ttf"
        ))
        .tweak(zero_tweak),
    );
    let prop = fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default();
    prop.insert(0, "langram_sans".to_owned());
    prop.insert(1, "langram_cjk".to_owned());

    let mono = fonts
        .families
        .entry(egui::FontFamily::Monospace)
        .or_default();
    mono.push("langram_sans".to_owned());
    mono.push("langram_cjk".to_owned());
    ctx.set_fonts(fonts);
}

#[cfg(all(not(target_os = "android"), not(target_os = "windows")))]
fn desktop_pick_file_dialog(title: &str, filter_label: &str, exts: &[&str]) -> Option<PathBuf> {
    let mut cmd = std::process::Command::new("zenity");
    cmd.arg("--file-selection");
    cmd.arg(format!("--title={}", title));
    if !exts.is_empty() {
        let mut patterns = Vec::new();
        for ext in exts {
            patterns.push(format!("*.{}", ext));
            patterns.push(format!("*.{}", ext.to_uppercase()));
        }
        cmd.arg(format!(
            "--file-filter={} | {}",
            filter_label,
            patterns.join(" ")
        ));
    }
    let out = cmd.output().ok()?;
    if out.status.success() {
        let path_str = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if !path_str.is_empty() {
            return Some(PathBuf::from(path_str));
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn desktop_pick_file_dialog(title: &str, filter_label: &str, exts: &[&str]) -> Option<PathBuf> {
    #[repr(C)]
    struct OpenFileNameW {
        l_struct_size: u32,
        hwnd_owner: *mut core::ffi::c_void,
        h_instance: *mut core::ffi::c_void,
        lpstr_filter: *const u16,
        lpstr_custom_filter: *mut u16,
        n_max_cust_filter: u32,
        n_filter_index: u32,
        lpstr_file: *mut u16,
        n_max_file: u32,
        lpstr_file_title: *mut u16,
        n_max_file_title: u32,
        lpstr_initial_dir: *const u16,
        lpstr_title: *const u16,
        flags: u32,
        n_file_offset: u16,
        n_file_extension: u16,
        lpstr_def_ext: *const u16,
        l_cust_data: isize,
        lpfn_hook: *const core::ffi::c_void,
        lp_template_name: *const u16,
        pv_reserved: *mut core::ffi::c_void,
        dw_reserved: u32,
        flags_ex: u32,
    }

    #[link(name = "comdlg32")]
    extern "system" {
        fn GetOpenFileNameW(ofn: *mut OpenFileNameW) -> i32;
    }

    let mut filter_u16: Vec<u16> = Vec::new();
    if !exts.is_empty() {
        let pat: Vec<String> = exts.iter().map(|e| format!("*.{}", e)).collect();
        filter_u16.extend(filter_label.encode_utf16());
        filter_u16.push(0);
        filter_u16.extend(pat.join(";").encode_utf16());
        filter_u16.push(0);
    }
    let all_label = &i18n::tr().dialog_filter_all;
    filter_u16.extend(all_label.encode_utf16());
    filter_u16.push(0);
    filter_u16.extend("*.*".encode_utf16());
    filter_u16.push(0);
    filter_u16.push(0);

    let mut title_u16: Vec<u16> = title.encode_utf16().collect();
    title_u16.push(0);

    let mut file_buf = vec![0u16; 4096];
    let mut ofn = OpenFileNameW {
        l_struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
        hwnd_owner: core::ptr::null_mut(),
        h_instance: core::ptr::null_mut(),
        lpstr_filter: filter_u16.as_ptr(),
        lpstr_custom_filter: core::ptr::null_mut(),
        n_max_cust_filter: 0,
        n_filter_index: 1,
        lpstr_file: file_buf.as_mut_ptr(),
        n_max_file: file_buf.len() as u32,
        lpstr_file_title: core::ptr::null_mut(),
        n_max_file_title: 0,
        lpstr_initial_dir: core::ptr::null(),
        lpstr_title: title_u16.as_ptr(),
        // OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR
        flags: 0x0008_0000 | 0x0000_1000 | 0x0000_0800 | 0x0000_0008,
        n_file_offset: 0,
        n_file_extension: 0,
        lpstr_def_ext: core::ptr::null(),
        l_cust_data: 0,
        lpfn_hook: core::ptr::null(),
        lp_template_name: core::ptr::null(),
        pv_reserved: core::ptr::null_mut(),
        dw_reserved: 0,
        flags_ex: 0,
    };

    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok != 0 {
        let len = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
        if len > 0 {
            if let Ok(s) = String::from_utf16(&file_buf[..len]) {
                return Some(PathBuf::from(s));
            }
        }
    }
    None
}

#[cfg(all(not(target_os = "android"), not(target_os = "windows")))]
fn desktop_open_path(path: &std::path::Path) {
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
}

#[cfg(target_os = "windows")]
fn desktop_open_path(path: &std::path::Path) {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: *mut core::ffi::c_void,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> isize;
    }
    let op: Vec<u16> = "open\0".encode_utf16().collect();
    let mut file_u16: Vec<u16> = path.as_os_str().encode_wide().collect();
    file_u16.push(0);
    unsafe {
        ShellExecuteW(
            core::ptr::null_mut(),
            op.as_ptr(),
            file_u16.as_ptr(),
            core::ptr::null(),
            core::ptr::null(),
            1, // SW_SHOWNORMAL
        );
    }
}

#[cfg(target_os = "linux")]
fn send_os_notification(title: &str, body: &str) {
    let title = title.to_owned();
    let body = body.to_owned();
    std::thread::spawn(move || {
        let _ = std::process::Command::new("notify-send")
            .arg("-a")
            .arg("LANgram")
            .arg("--")
            .arg(title)
            .arg(body)
            .status();
    });
}

#[cfg(target_os = "windows")]
fn send_os_notification(title: &str, body: &str) {
    use std::os::windows::process::CommandExt;
    let esc_xml = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&apos;")
    };
    let t = esc_xml(title);
    let b = esc_xml(body);
    let script = format!(
        "[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] > $null; \
         [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] > $null; \
         $xml = New-Object Windows.Data.Xml.Dom.XmlDocument; \
         $xml.LoadXml('<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>'); \
         $toast = [Windows.UI.Notifications.ToastNotification]::new($xml); \
         [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('LANgram').Show($toast)",
        t, b
    );
    std::thread::spawn(move || {
        let _ = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
            .creation_flags(0x0800_0000)
            .status();
    });
}

#[cfg(all(not(target_os = "linux"), not(target_os = "windows")))]
fn send_os_notification(_title: &str, _body: &str) {}
