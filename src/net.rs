use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const DISCOVERY_PORT: u16 = 45821;
const MAX_MSG_BYTES: u64 = 40 * 1024 * 1024;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ReplyRef {
    pub msg_id: u64,
    pub sender_name: String,
    pub preview: String,
}
const HEARTBEAT_SECS: u64 = 2;

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum WireMsg {
    Hello {
        id: String,
        name: String,
        tcp_port: u16,
        #[serde(default)]
        avatar_hash: Option<String>,
    },
    Bye {
        id: String,
    },
    Chat {
        msg_id: u64,
        from_id: String,
        from_name: String,
        #[serde(default)]
        from_port: u16,
        is_group: bool,
        text: String,
        #[serde(default)]
        reply_to: Option<ReplyRef>,
    },
    MediaMsg {
        msg_id: u64,
        from_id: String,
        from_name: String,
        #[serde(default)]
        from_port: u16,
        is_group: bool,
        media_kind: String,
        filename: String,
        #[serde(default)]
        caption: String,
        data_b64: String,
        #[serde(default)]
        reply_to: Option<ReplyRef>,
    },
    SyncRequest {
        from_id: String,
        tcp_port: u16,
    },
    SyncBatch {
        messages: Vec<SyncItem>,
    },
    PeerList {
        from_id: String,
        peers: Vec<PeerInfo>,
    },
    EditMsg {
        msg_id: u64,
        from_id: String,
        is_group: bool,
        new_text: String,
    },
    DeleteMsg {
        msg_id: u64,
        from_id: String,
        is_group: bool,
    },
    ReactMsg {
        msg_id: u64,
        from_id: String,
        is_group: bool,
        emoji: String,
        add: bool,
    },
    AvatarRequest {
        from_id: String,
    },
    AvatarData {
        id: String,
        hash: String,
        data_b64: String,
    },
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct PeerInfo {
    pub id: String,
    pub name: String,
    pub ip: String,
    pub tcp_port: u16,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct SyncItem {
    pub msg_id: u64,
    pub from_id: String,
    pub from_name: String,
    pub text: String,
    pub time: String,
    #[serde(default)]
    pub edited: bool,
    #[serde(default)]
    pub reactions: HashMap<String, Vec<String>>,
}

#[derive(Debug, Clone)]
pub enum NetEvent {
    PeerSeen {
        id: String,
        name: String,
        addr: SocketAddr,
        avatar_hash: Option<String>,
    },
    PeerOffline {
        id: String,
    },
    MessageReceived {
        msg_id: u64,
        from_id: String,
        from_name: String,
        from_ip: IpAddr,
        from_port: u16,
        is_group: bool,
        text: String,
        reply_to: Option<ReplyRef>,
        bg_notified: bool,
    },
    MediaReceived {
        msg_id: u64,
        from_id: String,
        from_name: String,
        from_ip: IpAddr,
        from_port: u16,
        is_group: bool,
        kind: String,
        filename: String,
        caption: String,
        bytes: Vec<u8>,
        reply_to: Option<ReplyRef>,
        bg_notified: bool,
    },
    MessageDelivered {
        chat_id: String,
        msg_id: u64,
    },
    SendFailed {
        chat_id: String,
        msg_id: u64,
    },
    StatusNotice {
        text: String,
        is_error: bool,
    },
    SyncMessages {
        messages: Vec<SyncItem>,
    },
    PeerListReceived {
        from_id: String,
        peers: Vec<PeerInfo>,
    },
    MessageEdited {
        msg_id: u64,
        from_id: String,
        is_group: bool,
        new_text: String,
    },
    MessageDeleted {
        msg_id: u64,
        from_id: String,
        is_group: bool,
    },
    MessageReacted {
        msg_id: u64,
        from_id: String,
        is_group: bool,
        emoji: String,
        add: bool,
    },
    AvatarReceived {
        peer_id: String,
        hash: String,
        png_bytes: Vec<u8>,
    },
    Tick,
}

pub type BgNotifyFn = Arc<dyn Fn(&str, &str) + Send + Sync>;

pub struct NetHandle {
    pub my_id: String,
    pub tcp_port: u16,
    pub local_ip: Option<Ipv4Addr>,
    my_name: Arc<Mutex<String>>,
    my_avatar: Arc<Mutex<Option<(String, Vec<u8>)>>>,
    stop: Arc<AtomicBool>,
    msg_seq: AtomicU64,
    tx: Sender<NetEvent>,
    ctx: eframe::egui::Context,
    bg_notify: Arc<Mutex<Option<BgNotifyFn>>>,
    last_ui_ms: Arc<AtomicU64>,
    os_notify_enabled: Arc<AtomicBool>,
    os_notify_preview: Arc<AtomicBool>,
}

fn current_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn truncate_preview(s: &str, max: usize) -> String {
    let mut chars = s.chars();
    let out: String = chars.by_ref().take(max).collect();
    if chars.next().is_some() {
        format!("{}…", out)
    } else {
        out
    }
}

impl NetHandle {
    pub fn start(
        initial_name: String,
        initial_id: String,
        ctx: eframe::egui::Context,
    ) -> std::io::Result<(Self, Receiver<NetEvent>)> {
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let my_name = Arc::new(Mutex::new(initial_name));
        let my_avatar: Arc<Mutex<Option<(String, Vec<u8>)>>> = Arc::new(Mutex::new(None));
        let my_id = if initial_id.trim().is_empty() {
            generate_peer_id()
        } else {
            initial_id
        };
        let local_ip = detect_local_ip();

        let listener = TcpListener::bind("0.0.0.0:0")?;
        let tcp_port = listener.local_addr()?.port();

        let udp_socket = match UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT)) {
            Ok(s) => s,
            Err(_) => UdpSocket::bind("0.0.0.0:0")?,
        };
        let _ = udp_socket.set_broadcast(true);
        let _ = udp_socket.set_read_timeout(Some(Duration::from_millis(500)));

        let broadcast_targets = build_broadcast_targets(local_ip);
        let bg_notify: Arc<Mutex<Option<BgNotifyFn>>> = Arc::new(Mutex::new(None));
        let last_ui_ms = Arc::new(AtomicU64::new(current_epoch_ms()));
        let os_notify_enabled = Arc::new(AtomicBool::new(true));
        let os_notify_preview = Arc::new(AtomicBool::new(true));

        {
            let tx = tx.clone();
            let stop = Arc::clone(&stop);
            let ctx = ctx.clone();
            let my_id = my_id.clone();
            let my_name = Arc::clone(&my_name);
            let my_avatar = Arc::clone(&my_avatar);
            let bg_notify = Arc::clone(&bg_notify);
            let last_ui_ms = Arc::clone(&last_ui_ms);
            let os_notify_enabled = Arc::clone(&os_notify_enabled);
            let os_notify_preview = Arc::clone(&os_notify_preview);
            thread::spawn(move || {
                for incoming in listener.incoming() {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let Ok(stream) = incoming else {
                        continue;
                    };
                    let Ok(remote_addr) = stream.peer_addr() else {
                        continue;
                    };
                    let tx = tx.clone();
                    let ctx = ctx.clone();
                    let my_id = my_id.clone();
                    let my_name = Arc::clone(&my_name);
                    let my_avatar = Arc::clone(&my_avatar);
                    let bg_notify = Arc::clone(&bg_notify);
                    let last_ui_ms = Arc::clone(&last_ui_ms);
                    let os_notify_enabled = Arc::clone(&os_notify_enabled);
                    let os_notify_preview = Arc::clone(&os_notify_preview);
                    thread::spawn(move || {
                        handle_tcp_connection(
                            stream,
                            remote_addr,
                            &my_id,
                            &my_name,
                            &my_avatar,
                            tcp_port,
                            &tx,
                            &ctx,
                            &bg_notify,
                            &last_ui_ms,
                            &os_notify_enabled,
                            &os_notify_preview,
                        );
                    });
                }
            });
        }

        {
            let tx = tx.clone();
            let stop = Arc::clone(&stop);
            let ctx = ctx.clone();
            let my_id = my_id.clone();
            let my_name = Arc::clone(&my_name);
            let my_avatar = Arc::clone(&my_avatar);
            let udp_recv = udp_socket.try_clone()?;
            thread::spawn(move || {
                let mut buf = [0u8; 2048];
                let mut last_reply: HashMap<String, Instant> = HashMap::new();
                while !stop.load(Ordering::Relaxed) {
                    let Ok((len, src_addr)) = udp_recv.recv_from(&mut buf) else {
                        continue;
                    };
                    let Ok(msg) = serde_json::from_slice::<WireMsg>(&buf[..len]) else {
                        continue;
                    };
                    match msg {
                        WireMsg::Hello {
                            id,
                            name,
                            tcp_port: peer_port,
                            avatar_hash,
                        } => {
                            if id == my_id {
                                continue;
                            }
                            let peer_addr = SocketAddr::new(src_addr.ip(), peer_port);
                            let _ = tx.send(NetEvent::PeerSeen {
                                id: id.clone(),
                                name,
                                addr: peer_addr,
                                avatar_hash,
                            });
                            ctx.request_repaint();

                            let should_reply = match last_reply.get(&id) {
                                Some(t) => t.elapsed() >= Duration::from_secs(HEARTBEAT_SECS),
                                None => true,
                            };
                            if should_reply {
                                last_reply.insert(id, Instant::now());
                                let reply_name =
                                    my_name.lock().map(|n| n.clone()).unwrap_or_default();
                                let reply_av_hash = my_avatar
                                    .lock()
                                    .ok()
                                    .and_then(|g| g.as_ref().map(|(h, _)| h.clone()));
                                let hello = WireMsg::Hello {
                                    id: my_id.clone(),
                                    name: reply_name,
                                    tcp_port,
                                    avatar_hash: reply_av_hash,
                                };
                                if let Ok(data) = serde_json::to_vec(&hello) {
                                    let _ = udp_recv.send_to(&data, src_addr);
                                }
                            }
                        }
                        WireMsg::Bye { id } => {
                            if id != my_id {
                                let _ = tx.send(NetEvent::PeerOffline { id });
                                ctx.request_repaint();
                            }
                        }
                        WireMsg::Chat { .. }
                        | WireMsg::MediaMsg { .. }
                        | WireMsg::SyncRequest { .. }
                        | WireMsg::SyncBatch { .. }
                        | WireMsg::PeerList { .. }
                        | WireMsg::EditMsg { .. }
                        | WireMsg::DeleteMsg { .. }
                        | WireMsg::ReactMsg { .. }
                        | WireMsg::AvatarRequest { .. }
                        | WireMsg::AvatarData { .. } => {}
                    }
                }
            });
        }

        {
            let stop = Arc::clone(&stop);
            let tx = tx.clone();
            let ctx = ctx.clone();
            let my_id = my_id.clone();
            let my_name = Arc::clone(&my_name);
            let my_avatar = Arc::clone(&my_avatar);
            let targets = broadcast_targets.clone();
            thread::spawn(move || {
                let mut tick_count = 0u64;
                while !stop.load(Ordering::Relaxed) {
                    let name = my_name.lock().map(|n| n.clone()).unwrap_or_default();
                    let av_hash = my_avatar
                        .lock()
                        .ok()
                        .and_then(|g| g.as_ref().map(|(h, _)| h.clone()));
                    let hello = WireMsg::Hello {
                        id: my_id.clone(),
                        name,
                        tcp_port,
                        avatar_hash: av_hash,
                    };
                    if let Ok(data) = serde_json::to_vec(&hello) {
                        for target in &targets {
                            let _ = udp_socket.send_to(&data, target);
                        }
                    }
                    if tick_count % 2 == 1 {
                        let _ = tx.send(NetEvent::Tick);
                        ctx.request_repaint();
                    }
                    tick_count = tick_count.wrapping_add(1);
                    for _ in 0..20 {
                        if stop.load(Ordering::Relaxed) {
                            return;
                        }
                        thread::sleep(Duration::from_millis(100));
                    }
                }
            });
        }

        let handle = Self {
            my_id,
            tcp_port,
            local_ip,
            my_name,
            my_avatar,
            stop,
            msg_seq: AtomicU64::new(1),
            tx,
            ctx,
            bg_notify,
            last_ui_ms,
            os_notify_enabled,
            os_notify_preview,
        };
        Ok((handle, rx))
    }

    pub fn set_bg_notify(&self, cb: BgNotifyFn) {
        if let Ok(mut guard) = self.bg_notify.lock() {
            *guard = Some(cb);
        }
    }

    pub fn mark_ui_alive(&self) {
        self.last_ui_ms.store(current_epoch_ms(), Ordering::Relaxed);
    }

    pub fn set_os_notify_prefs(&self, enabled: bool, preview: bool) {
        self.os_notify_enabled.store(enabled, Ordering::Relaxed);
        self.os_notify_preview.store(preview, Ordering::Relaxed);
    }

    pub fn display_addr(&self) -> String {
        match self.local_ip {
            Some(ip) => format!("{}:{}", ip, self.tcp_port),
            None => format!("127.0.0.1:{}", self.tcp_port),
        }
    }

    pub fn network_key(&self) -> String {
        match self.local_ip {
            Some(ip) => {
                let [a, b, c, _] = ip.octets();
                format!("{}_{}_{}", a, b, c)
            }
            None => "local".to_owned(),
        }
    }

    pub fn network_label(&self) -> String {
        match self.local_ip {
            Some(ip) => {
                let [a, b, c, _] = ip.octets();
                format!("{}.{}.{}.x", a, b, c)
            }
            None => crate::i18n::tr().local_network.clone(),
        }
    }

    pub fn set_name(&self, new_name: String) {
        if let Ok(mut guard) = self.my_name.lock() {
            *guard = new_name.clone();
        }
        let av_hash = self
            .my_avatar
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|(h, _)| h.clone()));
        let hello = WireMsg::Hello {
            id: self.my_id.clone(),
            name: new_name,
            tcp_port: self.tcp_port,
            avatar_hash: av_hash,
        };
        let targets = build_broadcast_targets(self.local_ip);
        thread::spawn(move || {
            if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
                let _ = sock.set_broadcast(true);
                if let Ok(data) = serde_json::to_vec(&hello) {
                    for target in targets {
                        let _ = sock.send_to(&data, target);
                    }
                }
            }
        });
    }

    pub fn set_avatar(&self, avatar: Option<(String, Vec<u8>)>, peer_targets: Vec<SocketAddr>) {
        let av_hash = avatar.as_ref().map(|(h, _)| h.clone());
        let data_b64 = avatar.as_ref().map(|(_, bytes)| b64_encode(bytes));
        if let Ok(mut guard) = self.my_avatar.lock() {
            *guard = avatar;
        }
        let name = self.my_name.lock().map(|n| n.clone()).unwrap_or_default();
        let hello = WireMsg::Hello {
            id: self.my_id.clone(),
            name,
            tcp_port: self.tcp_port,
            avatar_hash: av_hash.clone(),
        };
        let bcast = build_broadcast_targets(self.local_ip);
        let my_id = self.my_id.clone();
        thread::spawn(move || {
            if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
                let _ = sock.set_broadcast(true);
                if let Ok(data) = serde_json::to_vec(&hello) {
                    for target in bcast {
                        let _ = sock.send_to(&data, target);
                    }
                }
            }
            if let (Some(hash), Some(b64)) = (av_hash, data_b64) {
                let pkt = WireMsg::AvatarData {
                    id: my_id,
                    hash,
                    data_b64: b64,
                };
                if let Ok(mut payload) = serde_json::to_string(&pkt) {
                    payload.push('\n');
                    for target in peer_targets {
                        let _ = send_tcp_bytes(target, payload.as_bytes());
                    }
                }
            }
        });
    }

    pub fn request_avatar(&self, target: SocketAddr) {
        let my_id = self.my_id.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        thread::spawn(move || {
            let Ok(mut stream) = TcpStream::connect_timeout(&target, Duration::from_secs(3)) else {
                return;
            };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(4)));
            let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
            let req = WireMsg::AvatarRequest { from_id: my_id };
            let Ok(mut line) = serde_json::to_string(&req) else {
                return;
            };
            line.push('\n');
            if stream.write_all(line.as_bytes()).is_err() || stream.flush().is_err() {
                return;
            }
            let mut resp = String::new();
            let mut reader = BufReader::new(stream.take(MAX_MSG_BYTES));
            if reader.read_line(&mut resp).is_err() {
                return;
            }
            if let Ok(WireMsg::AvatarData { id, hash, data_b64 }) =
                serde_json::from_str::<WireMsg>(&resp)
            {
                if let Some(png_bytes) = b64_decode(&data_b64) {
                    let _ = tx.send(NetEvent::AvatarReceived {
                        peer_id: id,
                        hash,
                        png_bytes,
                    });
                    ctx.request_repaint();
                }
            }
        });
    }

    pub fn next_msg_id(&self) -> u64 {
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let seq = self.msg_seq.fetch_add(1, Ordering::Relaxed);
        (now_ms << 12) ^ seq
    }

    pub fn send_chat(
        &self,
        chat_id: String,
        msg_id: u64,
        targets: Vec<SocketAddr>,
        is_group: bool,
        text: String,
        reply_to: Option<ReplyRef>,
    ) {
        if targets.is_empty() {
            return;
        }
        let from_id = self.my_id.clone();
        let from_name = self.my_name.lock().map(|n| n.clone()).unwrap_or_default();
        let packet = WireMsg::Chat {
            msg_id,
            from_id,
            from_name,
            from_port: self.tcp_port,
            is_group,
            text,
            reply_to,
        };
        let Ok(mut payload) = serde_json::to_string(&packet) else {
            return;
        };
        payload.push('\n');
        let bytes = Arc::new(payload.into_bytes());

        for addr in targets {
            let bytes = Arc::clone(&bytes);
            let tx = self.tx.clone();
            let ctx = self.ctx.clone();
            let chat_id = chat_id.clone();
            thread::spawn(move || {
                let ok = send_tcp_bytes(addr, &bytes).is_ok();
                if ok {
                    let _ = tx.send(NetEvent::MessageDelivered { chat_id, msg_id });
                    ctx.request_repaint();
                } else if !is_group {
                    let _ = tx.send(NetEvent::SendFailed { chat_id, msg_id });
                    ctx.request_repaint();
                }
            });
        }
    }

    pub fn send_media(
        &self,
        chat_id: String,
        msg_id: u64,
        targets: Vec<SocketAddr>,
        is_group: bool,
        kind: String,
        filename: String,
        caption: String,
        raw_bytes: Vec<u8>,
        reply_to: Option<ReplyRef>,
    ) {
        if targets.is_empty() {
            return;
        }
        let from_id = self.my_id.clone();
        let from_name = self.my_name.lock().map(|n| n.clone()).unwrap_or_default();
        let tcp_port = self.tcp_port;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        thread::spawn(move || {
            let data_b64 = b64_encode(&raw_bytes);
            let packet = WireMsg::MediaMsg {
                msg_id,
                from_id,
                from_name,
                from_port: tcp_port,
                is_group,
                media_kind: kind,
                filename,
                caption,
                data_b64,
                reply_to,
            };
            let Ok(mut payload) = serde_json::to_string(&packet) else {
                return;
            };
            payload.push('\n');
            let bytes = Arc::new(payload.into_bytes());
            for addr in targets {
                let bytes = Arc::clone(&bytes);
                let tx = tx.clone();
                let ctx = ctx.clone();
                let chat_id = chat_id.clone();
                thread::spawn(move || {
                    let ok = send_tcp_bytes_timeout(addr, &bytes, Duration::from_secs(20)).is_ok();
                    if ok {
                        let _ = tx.send(NetEvent::MessageDelivered { chat_id, msg_id });
                        ctx.request_repaint();
                    } else if !is_group {
                        let _ = tx.send(NetEvent::SendFailed { chat_id, msg_id });
                        ctx.request_repaint();
                    }
                });
            }
        });
    }

    pub fn send_edit(
        &self,
        msg_id: u64,
        targets: Vec<SocketAddr>,
        is_group: bool,
        new_text: String,
    ) {
        if targets.is_empty() {
            return;
        }
        let packet = WireMsg::EditMsg {
            msg_id,
            from_id: self.my_id.clone(),
            is_group,
            new_text,
        };
        let Ok(mut payload) = serde_json::to_string(&packet) else {
            return;
        };
        payload.push('\n');
        let bytes = Arc::new(payload.into_bytes());
        for addr in targets {
            let bytes = Arc::clone(&bytes);
            thread::spawn(move || {
                let _ = send_tcp_bytes(addr, &bytes);
            });
        }
    }

    pub fn send_delete(&self, msg_id: u64, targets: Vec<SocketAddr>, is_group: bool) {
        if targets.is_empty() {
            return;
        }
        let packet = WireMsg::DeleteMsg {
            msg_id,
            from_id: self.my_id.clone(),
            is_group,
        };
        let Ok(mut payload) = serde_json::to_string(&packet) else {
            return;
        };
        payload.push('\n');
        let bytes = Arc::new(payload.into_bytes());
        for addr in targets {
            let bytes = Arc::clone(&bytes);
            thread::spawn(move || {
                let _ = send_tcp_bytes(addr, &bytes);
            });
        }
    }

    pub fn send_react(
        &self,
        msg_id: u64,
        targets: Vec<SocketAddr>,
        is_group: bool,
        emoji: String,
        add: bool,
    ) {
        if targets.is_empty() {
            return;
        }
        let packet = WireMsg::ReactMsg {
            msg_id,
            from_id: self.my_id.clone(),
            is_group,
            emoji,
            add,
        };
        let Ok(mut payload) = serde_json::to_string(&packet) else {
            return;
        };
        payload.push('\n');
        let bytes = Arc::new(payload.into_bytes());
        for addr in targets {
            let bytes = Arc::clone(&bytes);
            thread::spawn(move || {
                let _ = send_tcp_bytes(addr, &bytes);
            });
        }
    }

    pub fn connect_manual(&self, raw_addr: String) {
        let trimmed = raw_addr.trim().to_owned();
        let Ok(addr) = trimmed.parse::<SocketAddr>() else {
            let _ = self.tx.send(NetEvent::StatusNotice {
                text: crate::i18n::tr().err_addr_format.clone(),
                is_error: true,
            });
            self.ctx.request_repaint();
            return;
        };
        let my_id = self.my_id.clone();
        let my_name = self.my_name.lock().map(|n| n.clone()).unwrap_or_default();
        let av_hash = self
            .my_avatar
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|(h, _)| h.clone()));
        let tcp_port = self.tcp_port;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();

        thread::spawn(move || {
            let result = (|| -> std::io::Result<()> {
                let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2))?;
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));

                let hello = WireMsg::Hello {
                    id: my_id.clone(),
                    name: my_name,
                    tcp_port,
                    avatar_hash: av_hash,
                };
                let mut line = serde_json::to_string(&hello)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
                line.push('\n');
                stream.write_all(line.as_bytes())?;
                stream.flush()?;

                let mut resp = String::new();
                let mut reader = BufReader::new(stream.take(MAX_MSG_BYTES));
                reader.read_line(&mut resp)?;
                if let Ok(WireMsg::Hello {
                    id,
                    name,
                    tcp_port: peer_port,
                    avatar_hash,
                }) = serde_json::from_str::<WireMsg>(&resp)
                {
                    if id != my_id {
                        let _ = tx.send(NetEvent::PeerSeen {
                            id,
                            name,
                            addr: SocketAddr::new(addr.ip(), peer_port),
                            avatar_hash,
                        });
                        let _ = tx.send(NetEvent::StatusNotice {
                            text: crate::i18n::tr().peer_added.clone(),
                            is_error: false,
                        });
                    }
                }
                Ok(())
            })();

            if result.is_err() {
                let _ = tx.send(NetEvent::StatusNotice {
                    text: crate::i18n::fmt1(&crate::i18n::tr().err_connect_failed_fmt, &trimmed),
                    is_error: true,
                });
            }
            ctx.request_repaint();
        });
    }

    pub fn probe_peer(&self, addr: SocketAddr) {
        if self.local_ip == Some(match addr.ip() {
            IpAddr::V4(v4) => v4,
            IpAddr::V6(_) => Ipv4Addr::UNSPECIFIED,
        }) && addr.port() == self.tcp_port
        {
            return;
        }
        let my_id = self.my_id.clone();
        let my_name = self.my_name.lock().map(|n| n.clone()).unwrap_or_default();
        let av_hash = self
            .my_avatar
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|(h, _)| h.clone()));
        let tcp_port = self.tcp_port;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();

        thread::spawn(move || {
            let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_secs(2)) else {
                return;
            };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));

            let hello = WireMsg::Hello {
                id: my_id.clone(),
                name: my_name,
                tcp_port,
                avatar_hash: av_hash,
            };
            let Ok(mut line) = serde_json::to_string(&hello) else {
                return;
            };
            line.push('\n');
            if stream.write_all(line.as_bytes()).is_err() || stream.flush().is_err() {
                return;
            }

            let mut resp = String::new();
            let mut reader = BufReader::new(stream.take(MAX_MSG_BYTES));
            if reader.read_line(&mut resp).is_err() {
                return;
            }
            if let Ok(WireMsg::Hello {
                id,
                name,
                tcp_port: peer_port,
                avatar_hash,
            }) = serde_json::from_str::<WireMsg>(&resp)
            {
                if id != my_id {
                    let _ = tx.send(NetEvent::PeerSeen {
                        id,
                        name,
                        addr: SocketAddr::new(addr.ip(), peer_port),
                        avatar_hash,
                    });
                    ctx.request_repaint();
                }
            }
        });
    }

    pub fn share_peers(&self, target: SocketAddr, peers: Vec<PeerInfo>) {
        if peers.is_empty() {
            return;
        }
        let packet = WireMsg::PeerList {
            from_id: self.my_id.clone(),
            peers,
        };
        let Ok(mut payload) = serde_json::to_string(&packet) else {
            return;
        };
        payload.push('\n');
        thread::spawn(move || {
            let _ = send_tcp_bytes(target, payload.as_bytes());
        });
    }

    pub fn shutdown(&self) {
        if self.stop.swap(true, Ordering::Relaxed) {
            return;
        }
        let bye = WireMsg::Bye {
            id: self.my_id.clone(),
        };
        if let Ok(data) = serde_json::to_vec(&bye) {
            if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
                let _ = sock.set_broadcast(true);
                for target in build_broadcast_targets(self.local_ip) {
                    let _ = sock.send_to(&data, target);
                }
            }
        }
    }
}

impl Drop for NetHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn handle_tcp_connection(
    stream: TcpStream,
    remote_addr: SocketAddr,
    my_id: &str,
    my_name: &Arc<Mutex<String>>,
    my_avatar: &Arc<Mutex<Option<(String, Vec<u8>)>>>,
    tcp_port: u16,
    tx: &Sender<NetEvent>,
    ctx: &eframe::egui::Context,
    bg_notify: &Arc<Mutex<Option<BgNotifyFn>>>,
    last_ui_ms: &Arc<AtomicU64>,
    os_notify_enabled: &Arc<AtomicBool>,
    os_notify_preview: &Arc<AtomicBool>,
) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let Ok(mut reply_stream) = stream.try_clone() else {
        return;
    };

    let mut line = String::new();
    let mut reader = BufReader::new(stream.take(MAX_MSG_BYTES));
    if reader.read_line(&mut line).is_err() || line.trim().is_empty() {
        return;
    }
    let Ok(msg) = serde_json::from_str::<WireMsg>(&line) else {
        return;
    };

    match msg {
        WireMsg::Hello {
            id,
            name,
            tcp_port: peer_port,
            avatar_hash,
        } => {
            if id != my_id {
                let _ = tx.send(NetEvent::PeerSeen {
                    id,
                    name,
                    addr: SocketAddr::new(remote_addr.ip(), peer_port),
                    avatar_hash,
                });
                ctx.request_repaint();

                let our_name = my_name.lock().map(|n| n.clone()).unwrap_or_default();
                let our_av_hash = my_avatar
                    .lock()
                    .ok()
                    .and_then(|g| g.as_ref().map(|(h, _)| h.clone()));
                let reply = WireMsg::Hello {
                    id: my_id.to_owned(),
                    name: our_name,
                    tcp_port,
                    avatar_hash: our_av_hash,
                };
                if let Ok(mut data) = serde_json::to_string(&reply) {
                    data.push('\n');
                    let _ = reply_stream.write_all(data.as_bytes());
                    let _ = reply_stream.flush();
                }
            }
        }
        WireMsg::Chat {
            msg_id,
            from_id,
            from_name,
            from_port,
            is_group,
            text,
            reply_to,
        } => {
            if from_id != my_id {
                let mut bg_notified = false;
                let now_ms = current_epoch_ms();
                let last_ui = last_ui_ms.load(Ordering::Relaxed);
                let ui_paused = now_ms.saturating_sub(last_ui) > 1500;
                if ui_paused && os_notify_enabled.load(Ordering::Relaxed) {
                    if let Ok(guard) = bg_notify.lock() {
                        if let Some(cb) = guard.as_ref() {
                            let s = crate::i18n::tr();
                            let title = if is_group {
                                crate::i18n::fmt1(&s.general_chat_sender_fmt, &from_name)
                            } else {
                                from_name.clone()
                            };
                            let body = if os_notify_preview.load(Ordering::Relaxed) {
                                truncate_preview(&text, 56)
                            } else {
                                s.new_message.clone()
                            };
                            cb(&title, &body);
                            bg_notified = true;
                        }
                    }
                }
                let _ = tx.send(NetEvent::MessageReceived {
                    msg_id,
                    from_id,
                    from_name,
                    from_ip: remote_addr.ip(),
                    from_port,
                    is_group,
                    text,
                    reply_to,
                    bg_notified,
                });
                ctx.request_repaint();
            }
        }
        WireMsg::MediaMsg {
            msg_id,
            from_id,
            from_name,
            from_port,
            is_group,
            media_kind: kind,
            filename,
            caption,
            data_b64,
            reply_to,
        } => {
            if from_id != my_id {
                if let Some(bytes) = b64_decode(&data_b64) {
                    let mut bg_notified = false;
                    let now_ms = current_epoch_ms();
                    let last_ui = last_ui_ms.load(Ordering::Relaxed);
                    let ui_paused = now_ms.saturating_sub(last_ui) > 1500;
                    if ui_paused && os_notify_enabled.load(Ordering::Relaxed) {
                        if let Ok(guard) = bg_notify.lock() {
                            if let Some(cb) = guard.as_ref() {
                                let s = crate::i18n::tr();
                                let title = if is_group {
                                    crate::i18n::fmt1(&s.general_chat_sender_fmt, &from_name)
                                } else {
                                    from_name.clone()
                                };
                                let label = match kind.as_str() {
                                    "video" => format!("🎬 {}", s.media_video),
                                    "gif" => "🎞 GIF".to_owned(),
                                    "file" => format!("📎 {}", s.media_file),
                                    _ => format!("🖼 {}", s.media_photo_short),
                                };
                                let body = if os_notify_preview.load(Ordering::Relaxed)
                                    && !caption.trim().is_empty()
                                {
                                    format!("{} {}", label, truncate_preview(&caption, 48))
                                } else {
                                    label
                                };
                                cb(&title, &body);
                                bg_notified = true;
                            }
                        }
                    }
                    let _ = tx.send(NetEvent::MediaReceived {
                        msg_id,
                        from_id,
                        from_name,
                        from_ip: remote_addr.ip(),
                        from_port,
                        is_group,
                        kind,
                        filename,
                        caption,
                        bytes,
                        reply_to,
                        bg_notified,
                    });
                    ctx.request_repaint();
                }
            }
        }
        WireMsg::Bye { id } => {
            if id != my_id {
                let _ = tx.send(NetEvent::PeerOffline { id });
                ctx.request_repaint();
            }
        }
        WireMsg::SyncBatch { messages } => {
            if !messages.is_empty() {
                let _ = tx.send(NetEvent::SyncMessages { messages });
                ctx.request_repaint();
            }
        }
        WireMsg::SyncRequest {
            from_id,
            tcp_port: peer_port,
        } => {
            if from_id != my_id {
                let _ = tx.send(NetEvent::PeerSeen {
                    id: from_id,
                    name: String::new(),
                    addr: SocketAddr::new(remote_addr.ip(), peer_port),
                    avatar_hash: None,
                });
                ctx.request_repaint();
            }
        }
        WireMsg::PeerList { from_id, peers } => {
            if from_id != my_id && !peers.is_empty() {
                let _ = tx.send(NetEvent::PeerListReceived { from_id, peers });
                ctx.request_repaint();
            }
        }
        WireMsg::EditMsg {
            msg_id,
            from_id,
            is_group,
            new_text,
        } => {
            if from_id != my_id {
                let _ = tx.send(NetEvent::MessageEdited {
                    msg_id,
                    from_id,
                    is_group,
                    new_text,
                });
                ctx.request_repaint();
            }
        }
        WireMsg::DeleteMsg {
            msg_id,
            from_id,
            is_group,
        } => {
            if from_id != my_id {
                let _ = tx.send(NetEvent::MessageDeleted {
                    msg_id,
                    from_id,
                    is_group,
                });
                ctx.request_repaint();
            }
        }
        WireMsg::ReactMsg {
            msg_id,
            from_id,
            is_group,
            emoji,
            add,
        } => {
            if from_id != my_id {
                let _ = tx.send(NetEvent::MessageReacted {
                    msg_id,
                    from_id,
                    is_group,
                    emoji,
                    add,
                });
                ctx.request_repaint();
            }
        }
        WireMsg::AvatarRequest { from_id } => {
            if from_id != my_id {
                let av = my_avatar.lock().ok().and_then(|g| g.clone());
                if let Some((hash, bytes)) = av {
                    let reply = WireMsg::AvatarData {
                        id: my_id.to_owned(),
                        hash,
                        data_b64: b64_encode(&bytes),
                    };
                    if let Ok(mut data) = serde_json::to_string(&reply) {
                        data.push('\n');
                        let _ = reply_stream.write_all(data.as_bytes());
                        let _ = reply_stream.flush();
                    }
                }
            }
        }
        WireMsg::AvatarData { id, hash, data_b64 } => {
            if id != my_id {
                if let Some(png_bytes) = b64_decode(&data_b64) {
                    let _ = tx.send(NetEvent::AvatarReceived {
                        peer_id: id,
                        hash,
                        png_bytes,
                    });
                    ctx.request_repaint();
                }
            }
        }
    }
}

fn send_tcp_bytes(addr: SocketAddr, bytes: &[u8]) -> std::io::Result<()> {
    send_tcp_bytes_timeout(addr, bytes, Duration::from_secs(3))
}

fn send_tcp_bytes_timeout(
    addr: SocketAddr,
    bytes: &[u8],
    timeout: Duration,
) -> std::io::Result<()> {
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))?;
    let _ = stream.set_write_timeout(Some(timeout));
    stream.write_all(bytes)?;
    stream.flush()
}

fn build_broadcast_targets(local_ip: Option<Ipv4Addr>) -> Vec<SocketAddr> {
    let mut targets = vec![
        SocketAddr::new(IpAddr::V4(Ipv4Addr::BROADCAST), DISCOVERY_PORT),
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), DISCOVERY_PORT),
    ];
    if let Some(ip) = local_ip {
        let [a, b, c, _] = ip.octets();
        let subnet_bcast = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(a, b, c, 255)), DISCOVERY_PORT);
        if !targets.contains(&subnet_bcast) {
            targets.push(subnet_bcast);
        }
    }
    targets
}

fn detect_local_ip() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    let _ = socket
        .connect("192.168.1.1:80")
        .or_else(|_| socket.connect("192.168.0.1:80"))
        .or_else(|_| socket.connect("10.0.0.1:80"))
        .or_else(|_| socket.connect("172.16.0.1:80"))
        .or_else(|_| socket.connect("8.8.8.8:80"));
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if !ip.is_unspecified() && !ip.is_loopback() => Some(ip),
        _ => None,
    }
}

pub fn generate_peer_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    format!("{:x}-{:x}", pid, nanos & 0xFFFF_FFFF_FFFF)
}

pub fn send_sync_batch(addr: SocketAddr, messages: Vec<SyncItem>) {
    if messages.is_empty() {
        return;
    }
    thread::spawn(move || {
        let packet = WireMsg::SyncBatch { messages };
        let Ok(mut payload) = serde_json::to_string(&packet) else {
            return;
        };
        payload.push('\n');
        let _ = send_tcp_bytes(addr, payload.as_bytes());
    });
}

fn b64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn b64_decode(input: &str) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some((b - b'A') as u32),
            b'a'..=b'z' => Some((b - b'a' + 26) as u32),
            b'0'..=b'9' => Some((b - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let bytes: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if bytes.len() % 4 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for chunk in bytes.chunks_exact(4) {
        let v0 = val(chunk[0])?;
        let v1 = val(chunk[1])?;
        let pad2 = chunk[2] == b'=';
        let pad3 = chunk[3] == b'=';
        let v2 = if pad2 { 0 } else { val(chunk[2])? };
        let v3 = if pad3 { 0 } else { val(chunk[3])? };
        let n = (v0 << 18) | (v1 << 12) | (v2 << 6) | v3;
        out.push(((n >> 16) & 0xFF) as u8);
        if !pad2 {
            out.push(((n >> 8) & 0xFF) as u8);
        }
        if !pad3 {
            out.push((n & 0xFF) as u8);
        }
    }
    Some(out)
}
