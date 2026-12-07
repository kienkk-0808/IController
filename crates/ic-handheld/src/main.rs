mod backlight;
mod input;
mod rumble;
mod ui;

use std::net::{SocketAddr, UdpSocket};
use std::thread;
use std::time::{Duration, Instant};

use backlight::{read_battery_pct, Backlight};
use ic_protocol::{
    DiscoverReq, InputState, Packet, Payload, SeqTracker, DEFAULT_DATA_PORT,
    DEFAULT_DISCOVERY_PORT,
};
use input::platform::EvdevReader;
use input::{FaceLayout, HotkeyAction, HotkeyDetector, RawGamepad};
use rumble::RumbleEngine;
use ui::{ConnectionUiState, FramebufferUi, UiSnapshot};

const HEARTBEAT_INTERVAL: Duration = Duration::from_millis(50);
const AUTO_DIM_DELAY: Duration = Duration::from_secs(15);

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let manual_host = arg_value(&args, "--host");
    let moto_path = arg_value(&args, "--moto");
    let deadzone: f32 = arg_value(&args, "--deadzone")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.08);

    println!("IController Handheld Client v{}", env!("CARGO_PKG_VERSION"));

    let rumble = RumbleEngine::new(moto_path.as_deref());
    let mut backlight = Backlight::new();
    let mut ui = FramebufferUi::new();

    let mut reader = match EvdevReader::open_auto() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Fatal: {e}");
            std::process::exit(1);
        }
    };

    let mut raw = RawGamepad::default();
    reader.init_ranges(&mut raw);

    let mut layout = FaceLayout::Xbox;
    let mut hotkeys = HotkeyDetector::default();
    let client_id = generate_client_id();

    let (pc_addr, host_name) = if let Some(ip) = manual_host {
        let addr = format!("{ip}:{DEFAULT_DATA_PORT}")
            .parse::<SocketAddr>()
            .expect("invalid --host IP");
        (addr, ip)
    } else {
        match discover_pc(
            client_id,
            &mut reader,
            &mut raw,
            &mut hotkeys,
            &mut ui,
            &mut backlight,
            &rumble,
            &mut layout,
        ) {
            Some(found) => found,
            None => {
                println!("Exit hotkey pressed during discovery.");
                rumble.stop();
                return;
            }
        }
    };

    let host_ip = pc_addr.ip().to_string();
    let mut local_ip = get_local_ip(Some(pc_addr));
    println!("Connecting to PC Host at {pc_addr} (local IP: {local_ip})...");
    ui.render_if_changed(&UiSnapshot {
        state: ConnectionUiState::Connecting {
            host_name: host_name.clone(),
            host_ip: host_ip.clone(),
        },
        local_ip: local_ip.clone(),
        battery_pct: read_battery_pct(),
        layout,
        rumble_pct: rumble.strength_pct(),
        screen_on: !backlight.is_dimmed(),
        auto_dim_secs_left: None,
    });

    let socket = UdpSocket::bind("0.0.0.0:0").expect("failed to bind UDP client socket");
    socket
        .set_nonblocking(true)
        .expect("failed to set nonblocking");

    let mut seq = 1u32;
    let mut tx_buf = Vec::with_capacity(64);
    let mut rx_buf = [0u8; 256];

    // Send ConnectReq.
    let conn_pkt = Packet::new(seq, Payload::ConnectReq { client_id });
    seq = seq.wrapping_add(1);
    conn_pkt.encode(&mut tx_buf);
    let _ = socket.send_to(&tx_buf, pc_addr);

    let mut rumble_seq = SeqTracker::default();
    let mut last_state = InputState::default();
    let mut last_send = Instant::now();
    let connected_at = Instant::now();
    let mut auto_dimmed = false;
    let mut player_num: Option<u8> = None;
    let mut battery_pct = read_battery_pct();
    let mut last_bat_check = Instant::now();

    println!("Active! Hold Menu+Start (1.5s) to exit, Menu+Select to toggle screen, Menu+Y to swap layout.");

    loop {
        let changed = reader.poll(&mut raw);

        if let Some(action) = hotkeys.update(&raw) {
            match action {
                HotkeyAction::Exit => {
                    println!("Exit hotkey pressed. Disconnecting...");
                    break;
                }
                HotkeyAction::ToggleBacklight => {
                    backlight.toggle();
                    auto_dimmed = true;
                }
                HotkeyAction::ToggleLayout => {
                    layout = layout.toggle();
                    println!("Layout switched to: {layout:?}");
                    rumble.pulse(120, 60);
                }
                HotkeyAction::RumbleUp => {
                    let pct = rumble.adjust_strength(25);
                    println!("Rumble strength: {pct}%");
                }
                HotkeyAction::RumbleDown => {
                    let pct = rumble.adjust_strength(-25);
                    println!("Rumble strength: {pct}%");
                }
            }
        }

        if !auto_dimmed && connected_at.elapsed() >= AUTO_DIM_DELAY {
            backlight.dim();
            auto_dimmed = true;
        }

        if last_bat_check.elapsed() >= Duration::from_secs(5) {
            battery_pct = read_battery_pct();
            local_ip = get_local_ip(Some(pc_addr));
            last_bat_check = Instant::now();
        }

        let auto_dim_secs_left = if !auto_dimmed && !backlight.is_dimmed() {
            let rem = AUTO_DIM_DELAY.saturating_sub(connected_at.elapsed());
            Some(rem.as_secs().max(1))
        } else {
            None
        };

        ui.render_if_changed(&UiSnapshot {
            state: ConnectionUiState::Connected {
                host_name: host_name.clone(),
                host_ip: host_ip.clone(),
                player_num,
            },
            local_ip: local_ip.clone(),
            battery_pct,
            layout,
            rumble_pct: rumble.strength_pct(),
            screen_on: !backlight.is_dimmed(),
            auto_dim_secs_left,
        });

        let state = raw.to_input_state(client_id, layout, deadzone);
        if changed && state != last_state || last_send.elapsed() >= HEARTBEAT_INTERVAL {
            let pkt = Packet::new(seq, Payload::InputState(state));
            seq = seq.wrapping_add(1);
            pkt.encode(&mut tx_buf);
            let _ = socket.send_to(&tx_buf, pc_addr);
            last_state = state;
            last_send = Instant::now();
        }

        // Receive RumbleCmd / ConnectAck from PC.
        while let Ok((len, _src)) = socket.recv_from(&mut rx_buf) {
            if let Ok(pkt) = Packet::decode(&rx_buf[..len]) {
                match pkt.payload {
                    Payload::ConnectAck { player_index } => {
                        player_num = Some(player_index + 1);
                        println!("Assigned Player {} on PC!", player_index + 1);
                        rumble.pulse(140, 100);
                    }
                    Payload::RumbleCmd(cmd) => {
                        if rumble_seq.accept(pkt.seq) {
                            rumble.set_rumble(cmd.large_motor, cmd.small_motor);
                        }
                    }
                    _ => {}
                }
            }
        }

        thread::sleep(Duration::from_millis(2));
    }

    rumble.stop();
    let disc = Packet::new(seq, Payload::Disconnect { client_id });
    disc.encode(&mut tx_buf);
    let _ = socket.send_to(&tx_buf, pc_addr);
}

#[allow(clippy::too_many_arguments)]
fn discover_pc(
    client_id: u32,
    reader: &mut EvdevReader,
    raw: &mut RawGamepad,
    hotkeys: &mut HotkeyDetector,
    ui: &mut FramebufferUi,
    backlight: &mut Backlight,
    rumble: &RumbleEngine,
    layout: &mut FaceLayout,
) -> Option<(SocketAddr, String)> {
    let sock = UdpSocket::bind("0.0.0.0:0").expect("failed to bind discovery socket");
    sock.set_broadcast(true).expect("failed to enable broadcast");
    sock.set_nonblocking(true)
        .expect("failed to set discovery nonblocking");

    let broadcast_addr: SocketAddr = format!("255.255.255.255:{DEFAULT_DISCOVERY_PORT}")
        .parse()
        .unwrap();
    let mut tx_buf = Vec::with_capacity(64);
    let mut rx_buf = [0u8; 256];
    let mut seq = 1u32;
    let mut last_bcast = Instant::now() - Duration::from_secs(1);

    println!("Searching for IController PC Host on LAN (port {DEFAULT_DISCOVERY_PORT})...");

    loop {
        let _ = reader.poll(raw);
        if let Some(action) = hotkeys.update(raw) {
            match action {
                HotkeyAction::Exit => return None,
                HotkeyAction::ToggleBacklight => backlight.toggle(),
                HotkeyAction::ToggleLayout => {
                    *layout = layout.toggle();
                    rumble.pulse(120, 60);
                }
                HotkeyAction::RumbleUp => {
                    rumble.adjust_strength(25);
                }
                HotkeyAction::RumbleDown => {
                    rumble.adjust_strength(-25);
                }
            }
        }

        let battery_pct = read_battery_pct();
        let local_ip = get_local_ip(None);
        ui.render_if_changed(&UiSnapshot {
            state: ConnectionUiState::Searching,
            local_ip,
            battery_pct,
            layout: *layout,
            rumble_pct: rumble.strength_pct(),
            screen_on: !backlight.is_dimmed(),
            auto_dim_secs_left: None,
        });

        if last_bcast.elapsed() >= Duration::from_millis(500) {
            let req = Packet::new(
                seq,
                Payload::DiscoverReq(DiscoverReq {
                    client_id,
                    battery_pct,
                    device_name: "RG35XX-H".to_string(),
                }),
            );
            seq = seq.wrapping_add(1);
            req.encode(&mut tx_buf);
            let _ = sock.send_to(&tx_buf, broadcast_addr);
            last_bcast = Instant::now();
        }

        if let Ok((len, src)) = sock.recv_from(&mut rx_buf) {
            if let Ok(Packet {
                payload: Payload::DiscoverAck(ack),
                ..
            }) = Packet::decode(&rx_buf[..len])
            {
                println!("Found PC '{}' at {}", ack.host_name, src.ip());
                return Some((SocketAddr::new(src.ip(), ack.data_port), ack.host_name));
            }
        }

        thread::sleep(Duration::from_millis(10));
    }
}

fn get_local_ip(peer: Option<SocketAddr>) -> String {
    let targets = [
        peer,
        "1.1.1.1:80".parse().ok(),
        "192.168.0.1:80".parse().ok(),
        "10.0.0.1:80".parse().ok(),
    ];
    for target in targets.into_iter().flatten() {
        if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
            if sock.connect(target).is_ok() {
                if let Ok(addr) = sock.local_addr() {
                    let ip = addr.ip();
                    if !ip.is_unspecified() && !ip.is_loopback() {
                        return ip.to_string();
                    }
                }
            }
        }
    }
    "--".to_string()
}

fn arg_value(args: &[String], flag: &str) -> Option<String> {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| w[1].clone())
}

fn generate_client_id() -> u32 {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0x1234_5678);
    ts ^ 0x5247_3335
}
