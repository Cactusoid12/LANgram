#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

fn parse_arg(flag: &str) -> Option<String> {
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == flag {
            return args.next();
        }
        if let Some(v) = a.strip_prefix(&format!("{flag}=")) {
            return Some(v.to_owned());
        }
    }
    None
}

fn desktop_data_dir(profile: Option<&str>) -> Option<PathBuf> {
    let base: Option<PathBuf> = {
        #[cfg(target_os = "windows")]
        {
            std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("langram"))
        }
        #[cfg(not(target_os = "windows"))]
        {
            std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
                .map(|d| d.join("langram"))
        }
    };
    base.map(|dir| match profile {
        Some(p) if !p.trim().is_empty() => dir.join("profiles").join(p.trim()),
        _ => dir,
    })
}

fn load_or_create_identity(data_dir: &Option<PathBuf>) -> (String, String) {
    let fallback_name = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| langram::i18n::tr().default_pc.clone());
    let Some(dir) = data_dir else {
        return (langram::net::generate_peer_id(), fallback_name);
    };
    let path = dir.join("settings.json");
    if let Ok(raw) = std::fs::read_to_string(&path) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            let id = val
                .get("device_id")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(str::to_owned);
            let name = val
                .get("device_name")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| fallback_name.clone());
            if let Some(id) = id {
                return (id, name);
            }
        }
    }
    let id = langram::net::generate_peer_id();
    let _ = std::fs::create_dir_all(dir);
    let doc = serde_json::json!({
        "device_id": id,
        "device_name": fallback_name,
    });
    let _ = std::fs::write(&path, serde_json::to_string_pretty(&doc).unwrap_or_default());
    (id, fallback_name)
}

fn run_daemon(profile: Option<String>) {
    let running = Arc::new(AtomicBool::new(true));
    let _r = Arc::clone(&running);

    let data_dir = desktop_data_dir(profile.as_deref());
    let (id, name) = load_or_create_identity(&data_dir);

    let ctx = eframe::egui::Context::default();
    let Ok((net, rx)) = langram::net::NetHandle::start(name, id.clone(), ctx) else {
        eprintln!("LANgram daemon: {}", langram::i18n::tr().err_net_start);
        return;
    };
    eprintln!("LANgram daemon started: id={id} addr={}", net.display_addr());
    while running.load(Ordering::Relaxed) {
        while let Ok(ev) = rx.try_recv() {
            if let langram::net::NetEvent::PeerSeen { name, addr, .. } = ev {
                eprintln!("Online: {name} ({addr})");
            }
        }
        thread::sleep(Duration::from_millis(500));
    }
    net.shutdown();
}

fn build_app_icon() -> eframe::egui::IconData {
    fn sd_round_box(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
        let qx = (px - cx).abs() - (hx - r);
        let qy = (py - cy).abs() - (hy - r);
        (qx.max(0.0_f32)).hypot(qy.max(0.0_f32)) + qx.max(qy).min(0.0_f32) - r
    }
    let size = 64usize;
    let mut rgba = Vec::with_capacity(size * size * 4);
    let aa = 1.2_f32 / size as f32;
    for y in 0..size {
        let v = (y as f32 + 0.5_f32) / size as f32;
        for x in 0..size {
            let u = (x as f32 + 0.5_f32) / size as f32;
            let t = (u * 0.45_f32 + v * 0.55_f32).clamp(0.0_f32, 1.0_f32);
            let mut r = 55.0_f32 + (23.0_f32 - 55.0_f32) * t;
            let mut g = 174.0_f32 + (120.0_f32 - 174.0_f32) * t;
            let mut b = 226.0_f32 + (192.0_f32 - 226.0_f32) * t;
            let d = sd_round_box(u, v, 0.39_f32, 0.50_f32, 0.068_f32, 0.26_f32, 0.034_f32)
                .min(sd_round_box(u, v, 0.50_f32, 0.692_f32, 0.18_f32, 0.068_f32, 0.034_f32));
            let fg = (0.5_f32 - d / aa).clamp(0.0_f32, 1.0_f32);
            r = r * (1.0_f32 - fg) + 255.0_f32 * fg;
            g = g * (1.0_f32 - fg) + 255.0_f32 * fg;
            b = b * (1.0_f32 - fg) + 255.0_f32 * fg;
            rgba.extend_from_slice(&[r.round() as u8, g.round() as u8, b.round() as u8, 255]);
        }
    }
    eframe::egui::IconData {
        rgba,
        width: size as u32,
        height: size as u32,
    }
}

fn main() -> eframe::Result<()> {
    // Clean up old binary left behind after a self-update on Windows/Linux
    if let Ok(cur_exe) = std::env::current_exe() {
        let old_exe = PathBuf::from(format!("{}.old", cur_exe.display()));
        if old_exe.exists() {
            let _ = std::fs::remove_file(old_exe);
        }
    }

    langram::i18n::set_active_language(langram::i18n::detect_system_language());

    let profile = parse_arg("--profile");
    if std::env::args().any(|a| a == "--daemon") {
        run_daemon(profile);
        return Ok(());
    }

    #[cfg(target_os = "linux")]
    {
        std::env::set_var("XMODIFIERS", "@im=none");
    }

    let data_dir = desktop_data_dir(profile.as_deref());
    let settings_path = data_dir.as_ref().map(|d| d.join("settings.json"));
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([860.0, 560.0])
            .with_min_inner_size([340.0, 480.0])
            .with_icon(build_app_icon()),
        ..Default::default()
    };
    eframe::run_native(
        "LANgram",
        options,
        Box::new(move |cc| {
            Box::new(langram::app::LanGramApp::new(
                cc,
                settings_path,
                data_dir,
                None,
                None,
            ))
        }),
    )
}
