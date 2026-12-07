# IController — RG35XX H (muOS) Wireless PC Gamepad

Bộ ứng dụng biến máy chơi game cầm tay **Anbernic RG35XX H** chạy **muOS** thành **tay cầm PC không dây độ trễ thấp** (giả lập Xbox 360 / DualShock 4 qua ViGEmBus trên Windows), hỗ trợ đầy đủ **2 analog sticks, D-Pad, L1/L2/R1/R2, L3/R3, rung (Force Feedback / Rumble)**, tự động tìm máy tính qua LAN và tối ưu pin (tắt/giảm độ sáng màn hình khi chơi).

## Tech Stack

- **Ngôn ngữ**: **Rust** (Cargo Workspace dùng chung giữa Handheld & PC).
- **Handheld Client (`ic-handheld`)**:
  - Target: `aarch64-unknown-linux-musl` (static binary chạy trực tiếp trên Allwinner H700 / muOS, không lo thiếu thư viện `glibc`).
  - Input: Linux `evdev` (`/dev/input/event*`).
  - Rumble: PMIC sysfs (`/sys/class/power_supply/axp2202-battery/moto`) kết hợp Software PWM, có fallback `EV_FF` / GPIO.
  - Đóng gói: Ứng dụng chuẩn muOS (`.muxapp` trong `MUOS/application/IController/`).
- **PC Host (`ic-pc`)**:
  - Target: Windows 10/11 (`x86_64-pc-windows-msvc`).
  - Virtual Controller: **ViGEmBus** (`vigem-client` crate) — giả lập Xbox 360 (XInput) hoặc DualShock 4, nhận callback rung từ game gửi ngược về handheld.
  - UI: System Tray + cửa sổ cấu hình nhẹ (tùy chọn `egui` / `tray-icon` ở Phase 5).
- **Transport**: UDP độ trễ thấp qua Wi-Fi LAN + UDP Broadcast Auto-Discovery (thiết kế tách lớp `Transport` để mở rộng sang USB RNDIS/ADB/Gadget ở Phase 6).

## Cấu trúc tài liệu thiết kế

| File | Mục đích |
| :--- | :--- |
| [docs/USER_GUIDE.md](docs/USER_GUIDE.md) | **Hướng dẫn sử dụng chi tiết** (cài đặt PC & muOS, kết nối, phím tắt, xử lý sự cố). |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Kiến trúc tổng thể, sơ đồ luồng dữ liệu, xử lý phần cứng RG35XX H (evdev, rumble PWM, màn hình, muOS) và PC host. |
| [docs/PROTOCOL.md](docs/PROTOCOL.md) | Đặc tả giao thức nhị phân UDP (Discovery, Input State, Rumble Feedback, Heartbeat, Failsafe chống kẹt rung). |
| [docs/PLAN.md](docs/PLAN.md) | Lộ trình phát triển theo từng Phase (Phase 0 -> Phase 6) kèm checklist và tiêu chí nghiệm thu chi tiết. |
| [docs/HANDOFF.md](docs/HANDOFF.md) | Hướng dẫn mang dự án sang máy khác để dev tiếp: cài toolchain, lệnh kiểm tra phần cứng RG35XX H ngày đầu, và prompt tiếp nối cho AI agent. |

## Cấu trúc Cargo Workspace dự kiến (sẽ tạo ở Phase 1)

```text
IController/
├── Cargo.toml                  # Workspace root
├── docs/                       # Tài liệu kiến trúc, giao thức, kế hoạch, handoff
├── crates/
│   ├── ic-protocol/            # Struct gói tin nhị phân, serialize/deserialize, CRC/seq
│   ├── ic-handheld/            # App chạy trên RG35XX H (evdev + rumble + UDP + HUD)
│   └── ic-pc/                  # App chạy trên Windows (UDP + ViGEmBus + Tray UI)
├── packaging/
│   └── muos/                   # Template mux_launch.sh, mux_launch.ini, icon, script đóng gói .muxapp
└── scripts/
    ├── probe-rg35xxh.sh        # Script chạy trên RG35XX H để khảo sát evdev & motor rung
    └── build-muxapp.ps1        # Script cross-compile & đóng gói .muxapp từ Windows
```

## Bắt đầu tiếp tục phát triển trên máy mới

Xem hướng dẫn chi tiết từng bước tại [docs/HANDOFF.md](docs/HANDOFF.md).
