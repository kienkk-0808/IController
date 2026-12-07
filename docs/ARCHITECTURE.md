# Kiến trúc hệ thống — IController

## 1. Tổng quan kiến trúc

Hệ thống gồm 3 thành phần chính trong cùng một Cargo Workspace (Rust):

```mermaid
flowchart LR
    subgraph Handheld["RG35XX H (muOS / Linux aarch64)"]
        EV["evdev Reader\n(/dev/input/event*)"]
        MAP["Button/Axis Mapper\n& Deadzone"]
        NET_H["UDP Client\n+ Auto-Discovery"]
        RMB["Rumble Engine\n(Software PWM / EV_FF)"]
        HUD["Minimal HUD / Backlight\n& Hotkey Manager"]
        EV --> MAP --> NET_H
        NET_H --> RMB
        MAP --> HUD
    end

    subgraph Network["Wi-Fi LAN (UDP / mở rộng USB sau)"]
        UP["Input Packets (~125-250 Hz)"]
        DOWN["Rumble & Config Packets"]
    end

    subgraph PC["Windows PC Host (x86_64)"]
        NET_P["UDP Server\n+ Discovery Responder"]
        VIGEM["ViGEmBus Client\n(Xbox 360 / DS4)"]
        GAME["PC Games / Steam / XInput"]
        TRAY["System Tray & Config UI"]
        NET_P --> VIGEM --> GAME
        GAME -. "Rumble Callback" .-> VIGEM -.-> NET_P
        TRAY <--> NET_P
    end

    NET_H -- "Input State" --> UP --> NET_P
    NET_P -- "Rumble (Large/Small)" --> DOWN --> NET_H
```

---

## 2. Chi tiết thành phần Handheld (`ic-handheld`)

### 2.1. Môi trường phần cứng RG35XX H (Allwinner H700 + muOS)
- **CPU/OS**: ARM64 (`aarch64`), Linux kernel tùy biến của muOS.
- **Biên dịch**: Build static binary với target `aarch64-unknown-linux-musl` để chạy độc lập trên mọi phiên bản muOS mà không phụ thuộc phiên bản `glibc` của firmware.
- **Tích hợp muOS**:
  - Thư mục cài đặt: `/mnt/mmc/MUOS/application/IController/` (hoặc SD2 `/mnt/sdcard/...`).
  - Entrypoint: `mux_launch.sh` + metadata `mux_launch.ini`, đóng gói thành file `.muxapp` (ZIP) để cài qua **Archive Manager** của muOS.
  - Khi chạy app, cần tạm dừng/tránh xung đột với hotkey daemon của muOS nếu cần, và khôi phục hoàn toàn độ sáng màn hình + tắt motor rung khi thoát (`trap` trên `EXIT`, `SIGINT`, `SIGTERM`).

### 2.2. Đọc Input (`evdev`)
- Mở thiết bị gamepad từ `/dev/input/event*` (tự động dò theo tên thiết bị hoặc capability `EV_KEY` + `EV_ABS` có `ABS_X`/`ABS_Y`, tránh hardcode số `eventX` vì có thể thay đổi giữa các bản muOS).
- Đọc non-blocking hoặc thread riêng ở tần số cao, gom trạng thái thành snapshot và gửi đi:
  - **Event-driven + Periodic heartbeat**: Gửi ngay lập tức khi có thay đổi nút/cần analog (giảm độ trễ tối đa < 2–5 ms trên LAN), đồng thời gửi nhịp giữ kết nối định kỳ (ví dụ mỗi 50 ms khi đứng yên) để PC biết tay cầm còn sống.
- **Mapping mặc định (RG35XX H -> Xbox 360)**:
  - `A/B/X/Y`: Hỗ trợ 2 chế độ chuyển đổi nhanh (Nintendo layout nguyên bản của máy vs Xbox layout đảo A↔B, X↔Y).
  - `D-Pad`: `HAT0X` / `HAT0Y` hoặc nút rời (tùy kernel muOS — sẽ xác nhận ở Phase 0).
  - `L1/R1`: LB / RB.
  - `L2/R2`: RG35XX H dùng nút số (digital) cho L2/R2 -> map sang Analog Trigger `0` hoặc `255`.
  - `L3/R3`: Nhấn 2 cần analog.
  - `Select / Start`: Back (View) / Start (Menu).
  - `Menu (F)`: Nút chức năng nội bộ (Giữ `Menu + Start` để thoát app; `Menu + Select` để bật/tắt màn hình tiết kiệm pin; `Menu + L1/R1` để chỉnh cường độ rung; `Menu + Y` để đổi layout A/B-X/Y; nhấn nhanh `Menu` gửi nút Xbox Guide).
- **Xử lý Analog Stick**:
  - RG35XX H có hiện tượng snap/deadzone phần cứng hoặc hơi lệch tâm -> áp dụng **Radial Deadzone** + **Calibration (auto-center lúc khởi động)** cấu hình được.

### 2.3. Hệ thống Rung (Rumble / Haptics Engine)
RG35XX H sử dụng 1 motor rung ERM đơn. Trên các máy Allwinner H700 (RG35XX Plus/H/SP), motor thường được điều khiển qua 1 trong 3 cơ chế (ưu tiên tự động dò theo thứ tự):

1. **PMIC Sysfs Backend (chính trên H700)**:
   - Đường dẫn phổ biến: `/sys/class/power_supply/axp2202-battery/moto` (ghi `1` để bật, `0` để tắt).
   - Vì node này thường là **On/Off nhị phân**, để mô phỏng cường độ rung (`0..255`) từ game (Xbox 360 gửi `large_motor: u8` + `small_motor: u8`), `ic-handheld` chạy một **Software PWM thread** (chu kỳ ~20–30 ms, tức 33–50 Hz):
     - Công thức gộp 2 motor: `effective = clamp(large * 0.75 + small * 0.45, 0..255) * user_strength_scale`.
     - Duty cycle tỷ lệ với `effective`, có ngưỡng tối thiểu (deadband, ví dụ `< 15` thì tắt hẳn để tránh motor kêu rè mà không quay).
2. **Linux Force Feedback (`EV_FF` / `FF_RUMBLE`) Backend**:
   - Nếu kernel/muOS bản mới expose `FF_RUMBLE` trực tiếp trên `/dev/input/event*`, ưu tiên dùng `ioctl(EVIOCSFF)` để kernel tự quản lý PWM mượt hơn.
3. **GPIO / Character Device Fallback**:
   - Dự phòng trường hợp đổi path trên firmware khác (cấu hình được qua `config.toml`).

> [!IMPORTANT]
> **Cơ chế chống kẹt rung (Rumble Failsafe — Bắt buộc)**:
> - RG35XX H nổi tiếng dễ bị kẹt rung nếu app crash hoặc mất kết nối khi motor đang bật.
> - **Watchdog timeout**: Nếu quá `500 ms` không nhận được gói rung mới hoặc mất heartbeat từ PC -> tự động ghi `0` để tắt motor.
> - **Signal & Drop guard**: Implement Rust `Drop` cho `RumbleController` + bắt `SIGINT`/`SIGTERM` + `trap` trong `mux_launch.sh` luôn ghi `0` ra sysfs khi thoát.

### 2.4. Màn hình & Tiết kiệm pin
- Giao diện tối giản trên màn hình 640×480 (có thể bắt đầu bằng TTY/Framebuffer nhẹ hoặc SDL2 ở Phase 4) hiển thị:
  - Trạng thái kết nối (Đang tìm PC / Đã kết nối tới `<PC Name> (<IP>)` / Ping ms).
  - % Pin RG35XX H (đọc từ `/sys/class/power_supply/axp2202-battery/capacity`).
  - Layout hiện tại (Xbox / Nintendo) & mức rung (0–100%).
  - Danh sách tổ hợp phím nhanh.
- **Screen Dim/Off Mode**: Sau khi kết nối 15 giây (hoặc nhấn `Menu + Select`), giảm độ sáng đèn nền (`/sys/class/backlight/.../brightness`) xuống `0` để tiết kiệm pin và tránh nóng máy; nhấn phím `Menu` bất kỳ để bật lại.

---

## 3. Chi tiết thành phần PC Host (`ic-pc`)

### 3.1. Giả lập tay cầm Windows (ViGEmBus)
- Sử dụng **ViGEmBus** (driver chuẩn công nghiệp dùng bởi DS4Windows, BetterJoy, Sunshine/Moonlight) thông qua crate Rust `vigem-client`.
- Hỗ trợ mặc định **Xbox 360 Virtual Controller** (tương thích 99% game PC / Steam / Game Pass mà không cần cài đặt thêm).
- Đăng ký **Notification Callback** từ ViGEmBus:
  - Khi game yêu cầu rung (`large_motor`, `small_motor`), callback ngay lập tức đóng gói `RumblePacket` gửi qua UDP về handheld.
- Tự động cắm/rút (plug-in / unplug) tay cầm ảo khi handheld kết nối hoặc timeout ngắt kết nối (ví dụ sau 3 giây mất tín hiệu), giúp Windows không bị giữ tay cầm "ma".

### 3.2. Hỗ trợ nhiều tay cầm (Multi-Controller)
- Kiến trúc quản lý phiên theo `client_id` (UUID/MAC rút gọn), cho phép cắm tối đa 4 máy RG35XX H cùng lúc vào 1 PC (mỗi máy tương ứng 1 `Xbox360Wired` target trong ViGEmBus).

### 3.3. Kiến trúc Transport mở rộng (Wi-Fi trước, USB sau)
Định nghĩa trait `Transport` trừu tượng ngay trong thiết kế:
```rust
pub trait Transport {
    fn send(&self, data: &[u8]) -> Result<()>;
    fn recv(&self, buf: &mut [u8]) -> Result<usize>;
}
```
- **Phase 1–5**: Implement `UdpTransport` (Wi-Fi LAN + Broadcast Discovery).
- **Phase 6**: Thêm `UsbTransport` (chạy trên giao thức y hệt qua USB RNDIS / Direct Link IP hoặc ADB port forwarding `adb forward` / USB HID Gadget nếu kernel hỗ trợ) mà **không phải sửa logic input/rumble/ViGEm**.

---

## 4. Rủi ro kỹ thuật & Biện pháp giảm thiểu

| Rủi ro | Ảnh hưởng | Giải pháp |
| :--- | :--- | :--- |
| Khác biệt path `evdev` hoặc mã trục analog giữa các bản muOS / revision RG35XX H | Nút bấm hoặc cần analog bị lệch | Viết script `probe-rg35xxh.sh` ở Phase 0 + dùng file `mapping.toml` linh hoạt, không hardcode cứng. |
| Motor rung bị kẹt khi app crash hoặc mất Wi-Fi | Máy rung liên tục gây khó chịu / hỏng motor | Watchdog 500 ms + Rust `Drop` + `trap` trong `mux_launch.sh` ghi `0` tắt motor. |
| Wi-Fi jitter gây trễ nút hoặc rớt gói | Cảm giác input lag | Gửi full-state snapshot (idempotent, mất 1 gói không làm kẹt nút) + sequence number bỏ qua gói đến muộn (out-of-order). |
| Windows Firewall chặn UDP port | Handheld không tìm thấy PC | Cung cấp script thêm Firewall rule tự động + cho phép nhập IP thủ công trên handheld nếu broadcast bị chặn. |
| Cross-compile Rust từ Windows sang Linux ARM64 gặp lỗi linker | Khó build trên máy khác | Dùng `cargo-zigbuild` hoặc `cross` (Docker) với target `aarch64-unknown-linux-musl`, ghi rõ trong `HANDOFF.md`. |
