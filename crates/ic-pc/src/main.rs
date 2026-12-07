#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::{HashMap, HashSet};
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui;
use ic_protocol::{
    DiscoverAck, InputState, Packet, Payload, RumbleCmd, SeqTracker, DEFAULT_DATA_PORT,
    DEFAULT_DISCOVERY_PORT,
};

const CLIENT_TIMEOUT: Duration = Duration::from_millis(3000);
const DISCOVERY_STALE: Duration = Duration::from_secs(6);
const RUMBLE_KEEPALIVE: Duration = Duration::from_millis(200);
const MAX_CONTROLLERS: usize = 4;
const VIGEM_RELEASE_URL: &str =
    "https://github.com/nefarius/ViGEmBus/releases/download/v1.22.0/ViGEmBus_1.22.0_x64_x86_arm64.exe";

#[derive(Clone)]
struct DiscoveredDevice {
    client_id: u32,
    device_name: String,
    battery_pct: u8,
    addr: SocketAddr,
    last_seen: Instant,
}

#[derive(Clone)]
struct ConnectedDeviceInfo {
    client_id: u32,
    device_name: String,
    player_index: u8,
    addr: SocketAddr,
    battery_pct: u8,
    buttons: u16,
    left_x: i16,
    left_y: i16,
    right_x: i16,
    right_y: i16,
    large_motor: u8,
    small_motor: u8,
}

#[derive(Clone, PartialEq, Eq)]
enum DriverStatus {
    Connected,
    Missing(String),
    Installing(String),
}

struct SharedState {
    driver_status: DriverStatus,
    discovered: HashMap<u32, DiscoveredDevice>,
    approved_clients: HashSet<u32>,
    connected_info: HashMap<u32, ConnectedDeviceInfo>,
    logs: Vec<String>,
}

impl SharedState {
    fn log(&mut self, msg: impl Into<String>) {
        let s = msg.into();
        println!("{s}");
        self.logs.push(s);
        if self.logs.len() > 50 {
            self.logs.remove(0);
        }
    }
}

enum UiCommand {
    ApproveAndConnect(u32),
    DisconnectClient(u32),
    TestRumble(u32),
    ClearScan,
    RetryVigemConnect,
    InstallVigemDriver,
}

fn main() -> eframe::Result<()> {
    let shared = Arc::new(Mutex::new(SharedState {
        driver_status: DriverStatus::Missing("Dang kiem tra...".to_string()),
        discovered: HashMap::new(),
        approved_clients: HashSet::new(),
        connected_info: HashMap::new(),
        logs: Vec::new(),
    }));

    let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<UiCommand>();
    let running = Arc::new(AtomicBool::new(true));

    let bg_shared = Arc::clone(&shared);
    let bg_running = Arc::clone(&running);
    thread::spawn(move || run_backend(bg_shared, cmd_rx, bg_running));

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([640.0, 520.0])
            .with_min_inner_size([540.0, 440.0])
            .with_title("IController - RG35XX H PC Host"),
        ..Default::default()
    };

    eframe::run_native(
        "IController",
        options,
        Box::new(move |_cc| Ok(Box::new(IControllerApp { shared, cmd_tx }))),
    )
}

struct IControllerApp {
    shared: Arc<Mutex<SharedState>>,
    cmd_tx: std::sync::mpsc::Sender<UiCommand>,
}

impl eframe::App for IControllerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(100));

        let snapshot = {
            let st = self.shared.lock().unwrap();
            (
                st.driver_status.clone(),
                st.discovered.values().cloned().collect::<Vec<_>>(),
                st.approved_clients.clone(),
                st.connected_info.values().cloned().collect::<Vec<_>>(),
                st.logs.clone(),
            )
        };
        let (driver_status, mut discovered, approved, mut connected, logs) = snapshot;
        discovered.sort_by_key(|d| d.client_id);
        connected.sort_by_key(|c| c.player_index);

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("IController - Bien RG35XX H thanh tay cam PC");
            ui.add_space(6.0);

            // Driver Status Banner
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    match &driver_status {
                        DriverStatus::Connected => {
                            ui.colored_label(
                                egui::Color32::from_rgb(60, 200, 100),
                                "[OK] ViGEmBus Driver: Da san sang",
                            );
                        }
                        DriverStatus::Missing(err) => {
                            ui.colored_label(
                                egui::Color32::from_rgb(235, 90, 80),
                                format!("[!] Thieu ViGEmBus Driver ({err})"),
                            );
                            if ui.button("Tai & Cai dat ViGEmBus tu dong").clicked() {
                                let _ = self.cmd_tx.send(UiCommand::InstallVigemDriver);
                            }
                            if ui.button("Thu ket noi lai").clicked() {
                                let _ = self.cmd_tx.send(UiCommand::RetryVigemConnect);
                            }
                        }
                        DriverStatus::Installing(msg) => {
                            ui.spinner();
                            ui.label(msg);
                        }
                    }
                });
            });

            ui.add_space(8.0);

            // Discovered Devices Section
            ui.horizontal(|ui| {
                ui.strong(format!(
                    "May RG35XX H tim thay tren mang LAN (UDP {DEFAULT_DISCOVERY_PORT})"
                ));
                if ui.button("Scan lai").clicked() {
                    let _ = self.cmd_tx.send(UiCommand::ClearScan);
                }
            });
            ui.add_space(4.0);

            egui::Frame::group(ui.style()).show(ui, |ui| {
                if discovered.is_empty() {
                    ui.label("Dang do tim... Hay mo app IController tren RG35XX H (cung Wi-Fi voi PC).");
                } else {
                    for dev in &discovered {
                        let is_connected = connected.iter().any(|c| c.client_id == dev.client_id);
                        let is_approved = approved.contains(&dev.client_id);

                        ui.horizontal(|ui| {
                            ui.strong(&dev.device_name);
                            ui.label(format!("IP: {}", dev.addr.ip()));
                            if dev.battery_pct <= 100 {
                                ui.label(format!("Pin: {}%", dev.battery_pct));
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if is_connected || is_approved {
                                        if ui.button("Ngat ket noi").clicked() {
                                            let _ = self
                                                .cmd_tx
                                                .send(UiCommand::DisconnectClient(dev.client_id));
                                        }
                                        if is_connected && ui.button("Test Rung").clicked() {
                                            let _ = self
                                                .cmd_tx
                                                .send(UiCommand::TestRumble(dev.client_id));
                                        }
                                    } else {
                                        let can_connect =
                                            matches!(driver_status, DriverStatus::Connected);
                                        if ui
                                            .add_enabled(
                                                can_connect,
                                                egui::Button::new("Chon & Bat dau"),
                                            )
                                            .clicked()
                                        {
                                            let _ = self.cmd_tx.send(
                                                UiCommand::ApproveAndConnect(dev.client_id),
                                            );
                                        }
                                    }
                                },
                            );
                        });
                        ui.separator();
                    }
                }
            });

            ui.add_space(8.0);

            // Connected Controllers Live State
            ui.strong(format!("Tay cam dang hoat dong ({}/{MAX_CONTROLLERS})", connected.len()));
            ui.add_space(4.0);
            egui::Frame::group(ui.style()).show(ui, |ui| {
                if connected.is_empty() {
                    ui.label("Chua co tay cam nao ket noi.");
                } else {
                    for c in &connected {
                        ui.horizontal(|ui| {
                            ui.colored_label(
                                egui::Color32::from_rgb(80, 180, 255),
                                format!("Player {}", c.player_index + 1),
                            );
                            ui.label(format!("{} ({})", c.device_name, c.addr.ip()));
                            ui.label(format!("Buttons: {:#06x}", c.buttons));
                            ui.label(format!(
                                "L:({},{}) R:({},{})",
                                c.left_x, c.left_y, c.right_x, c.right_y
                            ));
                            ui.label(format!("Rung: {}/{}", c.large_motor, c.small_motor));
                        });
                    }
                }
            });

            ui.add_space(8.0);
            ui.strong("Nhat ky (Log)");
            egui::ScrollArea::vertical()
                .max_height(120.0)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for line in &logs {
                        ui.monospace(line);
                    }
                });
        });
    }
}

fn run_backend(
    shared: Arc<Mutex<SharedState>>,
    cmd_rx: std::sync::mpsc::Receiver<UiCommand>,
    running: Arc<AtomicBool>,
) {
    let data_socket = Arc::new(
        UdpSocket::bind(("0.0.0.0", DEFAULT_DATA_PORT)).expect("failed to bind data UDP socket"),
    );
    let _ = data_socket.set_read_timeout(Some(Duration::from_millis(20)));

    let disc_socket = Arc::new(
        UdpSocket::bind(("0.0.0.0", DEFAULT_DISCOVERY_PORT))
            .expect("failed to bind discovery UDP socket"),
    );
    let _ = disc_socket.set_read_timeout(Some(Duration::from_millis(20)));

    let host_name = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "IC-PC-HOST".to_string());

    let seq_counter = Arc::new(AtomicU32::new(1));
    let mut manager = ControllerManager::new(
        Arc::clone(&data_socket),
        Arc::clone(&seq_counter),
        Arc::clone(&shared),
    );

    // Auto-trigger ViGEmBus install prompt if missing on startup
    if matches!(manager.driver_status(), DriverStatus::Missing(_)) {
        shared
            .lock()
            .unwrap()
            .log("Chua phat hien ViGEmBus driver. Nhan 'Tai & Cai dat ViGEmBus tu dong' de cai.");
    }

    let mut buf = [0u8; 1024];
    let mut tx_buf = Vec::with_capacity(128);

    while running.load(Ordering::Relaxed) {
        // 1. Process UI commands
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                UiCommand::ApproveAndConnect(client_id) => {
                    let dev_addr = {
                        let mut st = shared.lock().unwrap();
                        st.approved_clients.insert(client_id);
                        st.discovered.get(&client_id).map(|d| d.addr)
                    };
                    if let Some(addr) = dev_addr {
                        let seq = seq_counter.fetch_add(1, Ordering::Relaxed);
                        let ack = Packet::new(
                            seq,
                            Payload::DiscoverAck(DiscoverAck {
                                data_port: DEFAULT_DATA_PORT,
                                host_name: host_name.clone(),
                            }),
                        );
                        ack.encode(&mut tx_buf);
                        let _ = disc_socket.send_to(&tx_buf, addr);
                        shared
                            .lock()
                            .unwrap()
                            .log(format!("Da chon may {client_id:#010x} ({addr}), gui tin hieu ket noi..."));
                    }
                }
                UiCommand::DisconnectClient(client_id) => {
                    shared.lock().unwrap().approved_clients.remove(&client_id);
                    if let Some(addr) = manager.client_addr(client_id) {
                        let seq = seq_counter.fetch_add(1, Ordering::Relaxed);
                        let disc = Packet::new(seq, Payload::Disconnect { client_id });
                        disc.encode(&mut tx_buf);
                        let _ = data_socket.send_to(&tx_buf, addr);
                    }
                    manager.remove_client(client_id);
                }
                UiCommand::TestRumble(client_id) => {
                    if let Some(addr) = manager.client_addr(client_id) {
                        let seq = seq_counter.fetch_add(1, Ordering::Relaxed);
                        let pkt = Packet::new(
                            seq,
                            Payload::RumbleCmd(RumbleCmd {
                                large_motor: 200,
                                small_motor: 180,
                                duration_ms: 300,
                                flags: ic_protocol::rumble_flags::TEST_PULSE,
                            }),
                        );
                        pkt.encode(&mut tx_buf);
                        let _ = data_socket.send_to(&tx_buf, addr);
                        let stop_sock = Arc::clone(&data_socket);
                        let stop_seq = Arc::clone(&seq_counter);
                        thread::spawn(move || {
                            thread::sleep(Duration::from_millis(250));
                            let mut b = Vec::with_capacity(16);
                            let s = stop_seq.fetch_add(1, Ordering::Relaxed);
                            let stop = Packet::new(
                                s,
                                Payload::RumbleCmd(RumbleCmd {
                                    large_motor: 0,
                                    small_motor: 0,
                                    duration_ms: 0,
                                    flags: ic_protocol::rumble_flags::FORCE_STOP,
                                }),
                            );
                            stop.encode(&mut b);
                            let _ = stop_sock.send_to(&b, addr);
                        });
                    }
                }
                UiCommand::ClearScan => {
                    shared.lock().unwrap().discovered.clear();
                }
                UiCommand::RetryVigemConnect => {
                    manager.reconnect_vigem();
                }
                UiCommand::InstallVigemDriver => {
                    let s = Arc::clone(&shared);
                    s.lock().unwrap().driver_status =
                        DriverStatus::Installing("Dang tai ViGEmBus tu GitHub...".to_string());
                    thread::spawn(move || {
                        install_vigembus_windows(&s);
                    });
                }
            }
        }

        // Check if background ViGEm install finished and needs reconnect
        let needs_reconnect = {
            let st = shared.lock().unwrap();
            matches!(st.driver_status, DriverStatus::Installing(ref m) if m == "INSTALL_DONE")
        };
        if needs_reconnect {
            manager.reconnect_vigem();
        }

        // 2. Poll discovery socket
        if let Ok((len, src)) = disc_socket.recv_from(&mut buf) {
            if let Ok(Packet {
                payload: Payload::DiscoverReq(req),
                ..
            }) = Packet::decode(&buf[..len])
            {
                let approved = {
                    let mut st = shared.lock().unwrap();
                    st.discovered.insert(
                        req.client_id,
                        DiscoveredDevice {
                            client_id: req.client_id,
                            device_name: req.device_name.clone(),
                            battery_pct: req.battery_pct,
                            addr: src,
                            last_seen: Instant::now(),
                        },
                    );
                    st.approved_clients.contains(&req.client_id)
                };

                // Only reply DiscoverAck when user has selected this device
                if approved {
                    let seq = seq_counter.fetch_add(1, Ordering::Relaxed);
                    let ack = Packet::new(
                        seq,
                        Payload::DiscoverAck(DiscoverAck {
                            data_port: DEFAULT_DATA_PORT,
                            host_name: host_name.clone(),
                        }),
                    );
                    ack.encode(&mut tx_buf);
                    let _ = disc_socket.send_to(&tx_buf, src);
                }
            }
        }

        // 3. Poll data socket
        if let Ok((len, src)) = data_socket.recv_from(&mut buf) {
            if let Ok(pkt) = Packet::decode(&buf[..len]) {
                let approved = {
                    let st = shared.lock().unwrap();
                    match &pkt.payload {
                        Payload::ConnectReq { client_id } => st.approved_clients.contains(client_id),
                        Payload::InputState(s) => st.approved_clients.contains(&s.client_id),
                        _ => true,
                    }
                };
                if approved {
                    handle_packet(&mut manager, &data_socket, &seq_counter, &mut tx_buf, pkt, src);
                }
            }
        }

        manager.tick(&seq_counter);

        // Prune stale discovered devices
        {
            let mut st = shared.lock().unwrap();
            let now = Instant::now();
            let SharedState {
                discovered,
                connected_info,
                ..
            } = &mut *st;
            discovered.retain(|id, d| {
                now.duration_since(d.last_seen) < DISCOVERY_STALE
                    || connected_info.contains_key(id)
            });
        }
    }
}

fn install_vigembus_windows(shared: &Arc<Mutex<SharedState>>) {
    #[cfg(windows)]
    {
        let installer_path = std::env::temp_dir().join("ViGEmBusSetup.exe");
        let path_str = installer_path.to_string_lossy().to_string();

        shared
            .lock()
            .unwrap()
            .log(format!("Dang tai ViGEmBus ve {path_str}..."));

        let dl_status = std::process::Command::new("curl.exe")
            .args(["-L", "-sS", VIGEM_RELEASE_URL, "-o", &path_str])
            .status();

        match dl_status {
            Ok(st) if st.success() => {
                {
                    let mut s = shared.lock().unwrap();
                    s.driver_status = DriverStatus::Installing(
                        "Dang cai dat ViGEmBus (vui long chap nhan UAC neu hien)...".to_string(),
                    );
                    s.log("Tai xong. Dang chay bo cai dat ViGEmBus...");
                }
                let ps_cmd = format!(
                    "Start-Process -FilePath '{}' -ArgumentList '/passive','/norestart' -Verb RunAs -Wait",
                    path_str.replace('\'', "''")
                );
                let run_res = std::process::Command::new("powershell.exe")
                    .args(["-NoProfile", "-Command", &ps_cmd])
                    .status();

                match run_res {
                    Ok(r) if r.success() => {
                        let mut s = shared.lock().unwrap();
                        s.log("Cai dat ViGEmBus hoan tat! Dang ket noi driver...");
                        s.driver_status = DriverStatus::Installing("INSTALL_DONE".to_string());
                    }
                    other => {
                        let mut s = shared.lock().unwrap();
                        s.driver_status =
                            DriverStatus::Missing(format!("Cai dat bi huy hoac loi: {other:?}"));
                    }
                }
            }
            other => {
                let mut s = shared.lock().unwrap();
                s.driver_status = DriverStatus::Missing(format!("Loi tai ViGEmBus: {other:?}"));
            }
        }
    }
    #[cfg(not(windows))]
    {
        shared.lock().unwrap().driver_status =
            DriverStatus::Missing("Chi ho tro cai ViGEmBus tren Windows".to_string());
    }
}

fn handle_packet(
    manager: &mut ControllerManager,
    sock: &UdpSocket,
    seq_counter: &AtomicU32,
    tx_buf: &mut Vec<u8>,
    pkt: Packet,
    src: SocketAddr,
) {
    match pkt.payload {
        Payload::ConnectReq { client_id } => {
            if let Some(player_index) = manager.ensure_client(client_id, src) {
                let seq = seq_counter.fetch_add(1, Ordering::Relaxed);
                let ack = Packet::new(seq, Payload::ConnectAck { player_index });
                ack.encode(tx_buf);
                let _ = sock.send_to(tx_buf, src);
            }
        }
        Payload::InputState(state) => {
            manager.update_input(state, pkt.seq, src);
        }
        Payload::Ping { timestamp_ms } => {
            let seq = seq_counter.fetch_add(1, Ordering::Relaxed);
            let pong = Packet::new(seq, Payload::Pong { timestamp_ms });
            pong.encode(tx_buf);
            let _ = sock.send_to(tx_buf, src);
        }
        Payload::Disconnect { client_id } => {
            manager.remove_client(client_id);
        }
        _ => {}
    }
}

struct RumbleShared {
    addr: Mutex<SocketAddr>,
    last_large: Mutex<u8>,
    last_small: Mutex<u8>,
    last_sent: Mutex<Instant>,
}

struct ClientSession {
    player_index: u8,
    addr: SocketAddr,
    last_seen: Instant,
    seq_tracker: SeqTracker,
    rumble: Arc<RumbleShared>,
    backend: VirtualGamepadBackend,
}

struct ControllerManager {
    socket: Arc<UdpSocket>,
    seq_counter: Arc<AtomicU32>,
    shared: Arc<Mutex<SharedState>>,
    sessions: HashMap<u32, ClientSession>,
    #[cfg(windows)]
    vigem: Option<Arc<vigem_client::Client>>,
}

impl ControllerManager {
    fn new(
        socket: Arc<UdpSocket>,
        seq_counter: Arc<AtomicU32>,
        shared: Arc<Mutex<SharedState>>,
    ) -> Self {
        let mut mgr = Self {
            socket,
            seq_counter,
            shared,
            sessions: HashMap::new(),
            #[cfg(windows)]
            vigem: None,
        };
        mgr.reconnect_vigem();
        mgr
    }

    fn driver_status(&self) -> DriverStatus {
        self.shared.lock().unwrap().driver_status.clone()
    }

    fn reconnect_vigem(&mut self) {
        #[cfg(windows)]
        {
            match vigem_client::Client::connect() {
                Ok(c) => {
                    self.vigem = Some(Arc::new(c));
                    let mut st = self.shared.lock().unwrap();
                    st.driver_status = DriverStatus::Connected;
                    st.log("Da ket noi ViGEmBus driver.");
                }
                Err(e) => {
                    self.vigem = None;
                    let mut st = self.shared.lock().unwrap();
                    st.driver_status = DriverStatus::Missing(format!("{e:?}"));
                }
            }
        }
    }

    fn client_addr(&self, client_id: u32) -> Option<SocketAddr> {
        self.sessions.get(&client_id).map(|s| s.addr)
    }

    fn next_free_slot(&self) -> Option<u8> {
        for slot in 0..MAX_CONTROLLERS as u8 {
            if !self.sessions.values().any(|s| s.player_index == slot) {
                return Some(slot);
            }
        }
        None
    }

    fn ensure_client(&mut self, client_id: u32, addr: SocketAddr) -> Option<u8> {
        if let Some(session) = self.sessions.get_mut(&client_id) {
            session.addr = addr;
            session.last_seen = Instant::now();
            if let Ok(mut a) = session.rumble.addr.lock() {
                *a = addr;
            }
            return Some(session.player_index);
        }

        let slot = self.next_free_slot()?;
        let rumble = Arc::new(RumbleShared {
            addr: Mutex::new(addr),
            last_large: Mutex::new(0),
            last_small: Mutex::new(0),
            last_sent: Mutex::new(Instant::now()),
        });

        let backend = self.create_backend(Arc::clone(&rumble));

        {
            let mut st = self.shared.lock().unwrap();
            let (device_name, battery_pct) = st
                .discovered
                .get(&client_id)
                .map(|d| (d.device_name.clone(), d.battery_pct))
                .unwrap_or_else(|| ("RG35XX-H".to_string(), 255));
            st.log(format!("[Connect] {device_name} -> Player {} ({addr})", slot + 1));
            st.connected_info.insert(
                client_id,
                ConnectedDeviceInfo {
                    client_id,
                    device_name,
                    player_index: slot,
                    addr,
                    battery_pct,
                    buttons: 0,
                    left_x: 0,
                    left_y: 0,
                    right_x: 0,
                    right_y: 0,
                    large_motor: 0,
                    small_motor: 0,
                },
            );
        }

        self.sessions.insert(
            client_id,
            ClientSession {
                player_index: slot,
                addr,
                last_seen: Instant::now(),
                seq_tracker: SeqTracker::default(),
                rumble,
                backend,
            },
        );
        Some(slot)
    }

    fn create_backend(&self, rumble: Arc<RumbleShared>) -> VirtualGamepadBackend {
        #[cfg(windows)]
        if let Some(ref client) = self.vigem {
            match create_vigem_x360(
                client,
                Arc::clone(&self.socket),
                Arc::clone(&self.seq_counter),
                rumble,
            ) {
                Ok(target) => return VirtualGamepadBackend::VigemX360(target),
                Err(e) => self
                    .shared
                    .lock()
                    .unwrap()
                    .log(format!("Loi tao tay cam ao Xbox 360: {e}")),
            }
        }
        let _ = rumble;
        VirtualGamepadBackend::DryRun
    }

    fn update_input(&mut self, state: InputState, seq: u32, addr: SocketAddr) {
        if !self.sessions.contains_key(&state.client_id) {
            if self.ensure_client(state.client_id, addr).is_none() {
                return;
            }
        }
        if let Some(session) = self.sessions.get_mut(&state.client_id) {
            if !session.seq_tracker.accept(seq) {
                return;
            }
            session.last_seen = Instant::now();
            if session.addr != addr {
                session.addr = addr;
                if let Ok(mut a) = session.rumble.addr.lock() {
                    *a = addr;
                }
            }
            session.backend.update(&state);

            let large = *session.rumble.last_large.lock().unwrap();
            let small = *session.rumble.last_small.lock().unwrap();
            if let Some(info) = self
                .shared
                .lock()
                .unwrap()
                .connected_info
                .get_mut(&state.client_id)
            {
                info.addr = addr;
                info.buttons = state.buttons;
                info.left_x = state.left_x;
                info.left_y = state.left_y;
                info.right_x = state.right_x;
                info.right_y = state.right_y;
                info.large_motor = large;
                info.small_motor = small;
            }
        }
    }

    fn remove_client(&mut self, client_id: u32) {
        if let Some(session) = self.sessions.remove(&client_id) {
            let mut st = self.shared.lock().unwrap();
            st.connected_info.remove(&client_id);
            st.log(format!(
                "[Disconnect] client={client_id:#010x} (Player {})",
                session.player_index + 1
            ));
        }
    }

    fn tick(&mut self, seq_counter: &AtomicU32) {
        let now = Instant::now();
        let expired: Vec<u32> = self
            .sessions
            .iter()
            .filter_map(|(id, s)| {
                if now.duration_since(s.last_seen) > CLIENT_TIMEOUT {
                    Some(*id)
                } else {
                    None
                }
            })
            .collect();

        for id in expired {
            self.shared
                .lock()
                .unwrap()
                .log(format!("[Timeout] Mat ket noi tu {id:#010x}"));
            self.remove_client(id);
        }

        let mut buf = Vec::with_capacity(16);
        for session in self.sessions.values() {
            let large = *session.rumble.last_large.lock().unwrap();
            let small = *session.rumble.last_small.lock().unwrap();
            if large > 0 || small > 0 {
                let mut last_sent = session.rumble.last_sent.lock().unwrap();
                if now.duration_since(*last_sent) >= RUMBLE_KEEPALIVE {
                    *last_sent = now;
                    let seq = seq_counter.fetch_add(1, Ordering::Relaxed);
                    let pkt = Packet::new(
                        seq,
                        Payload::RumbleCmd(RumbleCmd {
                            large_motor: large,
                            small_motor: small,
                            duration_ms: 500,
                            flags: 0,
                        }),
                    );
                    pkt.encode(&mut buf);
                    let _ = self.socket.send_to(&buf, session.addr);
                }
            }
        }
    }
}

enum VirtualGamepadBackend {
    DryRun,
    #[cfg(windows)]
    VigemX360(vigem_client::Xbox360Wired<Arc<vigem_client::Client>>),
}

impl VirtualGamepadBackend {
    fn update(&mut self, state: &InputState) {
        match self {
            Self::DryRun => {}
            #[cfg(windows)]
            Self::VigemX360(target) => {
                let gamepad = vigem_client::XGamepad {
                    buttons: vigem_client::XButtons { raw: state.buttons },
                    left_trigger: state.left_trigger,
                    right_trigger: state.right_trigger,
                    thumb_lx: state.left_x,
                    thumb_ly: state.left_y,
                    thumb_rx: state.right_x,
                    thumb_ry: state.right_y,
                };
                if let Err(e) = target.update(&gamepad) {
                    eprintln!("ViGEm update error: {e:?}");
                }
            }
        }
    }
}

#[cfg(windows)]
fn create_vigem_x360(
    client: &Arc<vigem_client::Client>,
    socket: Arc<UdpSocket>,
    seq_counter: Arc<AtomicU32>,
    rumble: Arc<RumbleShared>,
) -> Result<vigem_client::Xbox360Wired<Arc<vigem_client::Client>>, String> {
    let id = vigem_client::TargetId::XBOX360_WIRED;
    let mut target = vigem_client::Xbox360Wired::new(Arc::clone(client), id);
    target.plugin().map_err(|e| format!("{e:?}"))?;
    target.wait_ready().map_err(|e| format!("{e:?}"))?;

    let notif = target.request_notification().map_err(|e| format!("{e:?}"))?;
    notif.spawn_thread(move |_, data| {
        let large = data.large_motor;
        let small = data.small_motor;
        let addr = *rumble.addr.lock().unwrap();
        *rumble.last_large.lock().unwrap() = large;
        *rumble.last_small.lock().unwrap() = small;
        *rumble.last_sent.lock().unwrap() = Instant::now();

        let mut buf = Vec::with_capacity(16);
        let seq = seq_counter.fetch_add(1, Ordering::Relaxed);
        let pkt = Packet::new(
            seq,
            Payload::RumbleCmd(RumbleCmd {
                large_motor: large,
                small_motor: small,
                duration_ms: 500,
                flags: 0,
            }),
        );
        pkt.encode(&mut buf);
        let _ = socket.send_to(&buf, addr);

        if large == 0 && small == 0 {
            let seq2 = seq_counter.fetch_add(1, Ordering::Relaxed);
            let pkt2 = Packet::new(
                seq2,
                Payload::RumbleCmd(RumbleCmd {
                    large_motor: 0,
                    small_motor: 0,
                    duration_ms: 0,
                    flags: ic_protocol::rumble_flags::FORCE_STOP,
                }),
            );
            pkt2.encode(&mut buf);
            let _ = socket.send_to(&buf, addr);
        }
    });

    Ok(target)
}
