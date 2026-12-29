use serde::{Deserialize, Serialize};
use std::fmt::Display;
use std::sync::{OnceLock, RwLock};

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    En,
    Ru,
    Es,
    Fr,
    Zh,
    Ja,
}

impl Language {
    pub const ALL: [Language; 6] = [
        Language::En,
        Language::Ru,
        Language::Es,
        Language::Fr,
        Language::Zh,
        Language::Ja,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Language::En => "en",
            Language::Ru => "ru",
            Language::Es => "es",
            Language::Fr => "fr",
            Language::Zh => "zh",
            Language::Ja => "ja",
        }
    }

    pub fn native_name(self) -> &'static str {
        match self {
            Language::En => "English",
            Language::Ru => "Русский",
            Language::Es => "Español",
            Language::Fr => "Français",
            Language::Zh => "中文 (简体)",
            Language::Ja => "日本語",
        }
    }

    pub fn from_locale_tag(tag: &str) -> Option<Self> {
        let cleaned = tag.trim();
        if cleaned.is_empty() || cleaned.eq_ignore_ascii_case("c") || cleaned.eq_ignore_ascii_case("posix") {
            return None;
        }
        let primary = cleaned
            .split(['_', '-', '.', '@', ':'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        match primary.as_str() {
            "en" => Some(Language::En),
            "ru" => Some(Language::Ru),
            "es" => Some(Language::Es),
            "fr" => Some(Language::Fr),
            "zh" => Some(Language::Zh),
            "ja" | "jp" => Some(Language::Ja),
            _ => None,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LanguagePref {
    #[default]
    System,
    En,
    Ru,
    Es,
    Fr,
    Zh,
    Ja,
}

impl LanguagePref {
    pub const ALL: [LanguagePref; 7] = [
        LanguagePref::System,
        LanguagePref::En,
        LanguagePref::Ru,
        LanguagePref::Es,
        LanguagePref::Fr,
        LanguagePref::Zh,
        LanguagePref::Ja,
    ];

    pub fn resolve(self, system_lang: Language) -> Language {
        match self {
            LanguagePref::System => system_lang,
            LanguagePref::En => Language::En,
            LanguagePref::Ru => Language::Ru,
            LanguagePref::Es => Language::Es,
            LanguagePref::Fr => Language::Fr,
            LanguagePref::Zh => Language::Zh,
            LanguagePref::Ja => Language::Ja,
        }
    }

    pub fn label(self, s: &Strings) -> String {
        match self {
            LanguagePref::System => s.lang_system.clone(),
            LanguagePref::En => Language::En.native_name().to_owned(),
            LanguagePref::Ru => Language::Ru.native_name().to_owned(),
            LanguagePref::Es => Language::Es.native_name().to_owned(),
            LanguagePref::Fr => Language::Fr.native_name().to_owned(),
            LanguagePref::Zh => Language::Zh.native_name().to_owned(),
            LanguagePref::Ja => Language::Ja.native_name().to_owned(),
        }
    }
}

#[derive(Deserialize, Clone)]
pub struct Strings {
    pub lang_system: String,
    pub theme_dark: String,
    pub theme_light: String,
    pub theme_amoled: String,
    pub accent_blue: String,
    pub accent_green: String,
    pub accent_purple: String,
    pub accent_orange: String,
    pub accent_pink: String,
    pub accent_teal: String,
    pub default_phone: String,
    pub default_pc: String,
    pub default_member: String,
    pub local_network: String,
    pub err_net_start: String,
    pub err_addr_format: String,
    pub peer_added: String,
    pub err_connect_failed_fmt: String,
    pub settings: String,
    pub manual_addr_hint: String,
    pub my_address_fmt: String,
    pub click_to_copy: String,
    pub update_available_short_fmt: String,
    pub update_btn: String,
    pub downloading_pct_fmt: String,
    pub downloading_fmt: String,
    pub search_chats_hint: String,
    pub draft_prefix_fmt: String,
    pub general_chat: String,
    pub general_chat_sender_fmt: String,
    pub online_count_sidebar_fmt: String,
    pub online_count_header_fmt: String,
    pub searching_devices: String,
    pub open_on_second_device: String,
    pub status_online: String,
    pub status_offline: String,
    pub no_chats_found: String,
    pub chat_fallback_title: String,
    pub fallback_kb_tooltip: String,
    pub search_btn: String,
    pub search_in_chat_tooltip: String,
    pub search_messages_hint: String,
    pub ime_find_btn: String,
    pub reply_header_fmt: String,
    pub editing_message: String,
    pub open_sys_kb_tooltip: String,
    pub emoji_tooltip: String,
    pub attach_tooltip: String,
    pub write_message_hint: String,
    pub edit_message_hint: String,
    pub send_short: String,
    pub save_short: String,
    pub kb_space: String,
    pub kb_hide: String,
    pub tab_media: String,
    pub tab_files: String,
    pub gallery_perm_title: String,
    pub gallery_perm_desc: String,
    pub gallery_perm_allow_btn: String,
    pub gallery_loading: String,
    pub gallery_empty: String,
    pub desktop_pick_media_btn: String,
    pub send_selected_fmt: String,
    pub reset_btn: String,
    pub pick_any_file_btn: String,
    pub pick_any_file_hint: String,
    pub media_video: String,
    pub media_video_fmt: String,
    pub media_gif: String,
    pub media_photo: String,
    pub media_photo_short: String,
    pub media_file: String,
    pub no_messages_found: String,
    pub empty_chat_title: String,
    pub empty_chat_subtitle: String,
    pub edited_with_ticks_fmt: String,
    pub edited_fmt: String,
    pub action_reply: String,
    pub action_copy: String,
    pub action_copy_text: String,
    pub action_open_media: String,
    pub action_edit: String,
    pub action_delete: String,
    pub action_close: String,
    pub action_open: String,
    pub label_message: String,
    pub label_media_file: String,
    pub back_btn: String,
    pub language_section: String,
    pub language_subtitle: String,
    pub avatar_section: String,
    pub avatar_subtitle: String,
    pub choose_photo_btn: String,
    pub device_name_section: String,
    pub device_name_subtitle: String,
    pub sys_kb_tooltip: String,
    pub device_name_hint: String,
    pub save_btn: String,
    pub appearance_section: String,
    pub theme_label: String,
    pub accent_label_fmt: String,
    pub preview_friend: String,
    pub preview_msg_in: String,
    pub preview_msg_out: String,
    pub notifications_section: String,
    pub notifications_enable: String,
    pub notifications_preview: String,
    pub notifications_os: String,
    pub test_notification_btn: String,
    pub history_net_section: String,
    pub wifi_subnet_fmt: String,
    pub saved_msgs_count_fmt: String,
    pub devices_online_fmt: String,
    pub clear_history_btn: String,
    pub updates_section: String,
    pub current_version_fmt: String,
    pub updates_repo_hint: String,
    pub updates_checking: String,
    pub updates_up_to_date: String,
    pub updates_available_fmt: String,
    pub error_fmt: String,
    pub check_updates_btn: String,
    pub download_update_btn: String,
    pub about_section: String,
    pub about_desc: String,
    pub new_message: String,
    pub device_name_saved: String,
    pub copied_to_clipboard: String,
    pub history_cleared: String,
    pub test_notify_title: String,
    pub test_notify_body: String,
    pub avatar_updated: String,
    pub avatar_cleared: String,
    pub installer_opened: String,
    pub dialog_pick_avatar: String,
    pub dialog_filter_images: String,
    pub dialog_pick_file: String,
    pub dialog_pick_media: String,
    pub dialog_filter_media: String,
    pub dialog_filter_all: String,
    pub err_save_media_local: String,
    pub err_read_image: String,
    pub err_unsupported_image_png_jpg: String,
    pub err_read_file: String,
    pub err_unsupported_image: String,
    pub err_compress_image: String,
    pub err_file_too_large: String,
    pub err_github_unreachable: String,
    pub err_invalid_json: String,
    pub err_no_platform_asset: String,
    pub err_download_failed: String,
    pub err_replace_binary_fmt: String,
    pub unit_mb: String,
    pub unit_kb: String,
    pub unit_b: String,
}

struct AllCatalogs {
    en: Strings,
    ru: Strings,
    es: Strings,
    fr: Strings,
    zh: Strings,
    ja: Strings,
}

static CATALOGS: OnceLock<AllCatalogs> = OnceLock::new();
static ACTIVE_LANG: RwLock<Language> = RwLock::new(Language::En);
static ANDROID_SYS_LANG: RwLock<Option<Language>> = RwLock::new(None);

fn load_catalog(code: &str, embedded: &str) -> Strings {
    // Allow optional external override next to the desktop binary (`locales/<code>.json`)
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let ext_path = dir.join("locales").join(format!("{code}.json"));
            if let Ok(raw) = std::fs::read_to_string(&ext_path) {
                if let Ok(parsed) = serde_json::from_str::<Strings>(&raw) {
                    return parsed;
                }
            }
        }
    }
    serde_json::from_str::<Strings>(embedded)
        .unwrap_or_else(|e| panic!("Invalid locale JSON for {code}: {e}"))
}

fn catalogs() -> &'static AllCatalogs {
    CATALOGS.get_or_init(|| AllCatalogs {
        en: load_catalog("en", include_str!("../locales/en.json")),
        ru: load_catalog("ru", include_str!("../locales/ru.json")),
        es: load_catalog("es", include_str!("../locales/es.json")),
        fr: load_catalog("fr", include_str!("../locales/fr.json")),
        zh: load_catalog("zh", include_str!("../locales/zh.json")),
        ja: load_catalog("ja", include_str!("../locales/ja.json")),
    })
}

pub fn strings_for(lang: Language) -> &'static Strings {
    let c = catalogs();
    match lang {
        Language::En => &c.en,
        Language::Ru => &c.ru,
        Language::Es => &c.es,
        Language::Fr => &c.fr,
        Language::Zh => &c.zh,
        Language::Ja => &c.ja,
    }
}

pub fn tr() -> &'static Strings {
    let lang = ACTIVE_LANG.read().map(|g| *g).unwrap_or(Language::En);
    strings_for(lang)
}

pub fn active_language() -> Language {
    ACTIVE_LANG.read().map(|g| *g).unwrap_or(Language::En)
}

pub fn set_active_language(lang: Language) {
    if let Ok(mut g) = ACTIVE_LANG.write() {
        *g = lang;
    }
}

pub fn set_android_system_locale(tag: &str) {
    let detected = Language::from_locale_tag(tag).unwrap_or(Language::En);
    if let Ok(mut g) = ANDROID_SYS_LANG.write() {
        *g = Some(detected);
    }
}

pub fn detect_system_language() -> Language {
    if let Ok(g) = ANDROID_SYS_LANG.read() {
        if let Some(lang) = *g {
            return lang;
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Some(tag) = detect_windows_ui_locale() {
            if let Some(lang) = Language::from_locale_tag(&tag) {
                return lang;
            }
        }
    }

    for var in ["LC_ALL", "LC_MESSAGES", "LANGUAGE", "LANG"] {
        if let Ok(val) = std::env::var(var) {
            for part in val.split(':') {
                let trimmed = part.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if let Some(lang) = Language::from_locale_tag(trimmed) {
                    return lang;
                }
                // If an explicit non-C system locale is set (e.g. de_DE.UTF-8), fallback to English
                if !trimmed.eq_ignore_ascii_case("c")
                    && !trimmed.eq_ignore_ascii_case("c.utf-8")
                    && !trimmed.eq_ignore_ascii_case("posix")
                {
                    return Language::En;
                }
            }
        }
    }

    Language::En
}

#[cfg(target_os = "windows")]
fn detect_windows_ui_locale() -> Option<String> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultLocaleName(lp_locale_name: *mut u16, cch_locale_name: i32) -> i32;
    }
    let mut buf = [0u16; 85];
    let len = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    if len > 1 {
        let slice = &buf[..(len as usize - 1)];
        String::from_utf16(slice).ok()
    } else {
        None
    }
}

pub fn fmt1(template: &str, arg: impl Display) -> String {
    template.replacen("{}", &arg.to_string(), 1)
}

pub fn fmt2(template: &str, arg1: impl Display, arg2: impl Display) -> String {
    let s1 = template.replacen("{}", &arg1.to_string(), 1);
    s1.replacen("{}", &arg2.to_string(), 1)
}
