# Kế hoạch phát triển (Roadmap) — IController

Tài liệu này chia dự án thành **7 Phase (Phase 0 -> Phase 6)** từ khảo sát phần cứng thực tế đến bản hoàn chỉnh có GUI và mở rộng USB. Mỗi task đều có checkbox để theo dõi tiến độ khi chuyển sang máy khác.

---

## Phase 0: Khảo sát phần cứng RG35XX H & Thiết lập môi trường
> **Mục tiêu**: Xác nhận chính xác các đường dẫn phần cứng trên bản muOS đang cài trên máy của bạn và đảm bảo máy dev mới có thể build cho cả Windows lẫn `aarch64-unknown-linux-musl`.

- [ ] Cài đặt môi trường trên máy dev mới theo [docs/HANDOFF.md](HANDOFF.md) (Rust, `aarch64-unknown-linux-musl`, `cargo-zigbuild` hoặc `cross`, ViGEmBus driver).
- [ ] Bật SSH trên RG35XX H (muOS: *Config -> Network -> Web Services -> SSH*) và kết nối thử từ PC.
- [ ] Chạy các lệnh khảo sát phần cứng trong `HANDOFF.md` để ghi lại vào file `docs/HARDWARE_NOTES.md`:
  - [ ] Tên & đường dẫn `/dev/input/event*` của bộ nút + 2 cần analog.
  - [ ] Bảng mã sự kiện thực tế (`evtest`) cho tất cả nút: D-Pad, A/B/X/Y, L1/L2/R1/R2, L3/R3, Select, Start, Menu, Vol+/-, và dải giá trị min/max của 2 cần analog.
  - [ ] Xác nhận cơ chế rung hoạt động thực tế (`/sys/class/power_supply/axp2202-battery/moto`, `/dev/input/event*` `EV_FF`, hay GPIO).
  - [ ] Xác nhận đường dẫn chỉnh độ sáng màn hình (`/sys/class/backlight/.../brightness`) và đọc % pin.

**Tiêu chí nghiệm thu (Exit Criteria)**:
- Ghi `1` và `0` làm RG35XX H rung và tắt rung đúng ý qua SSH.
- Build thành công 1 file binary Rust `"Hello RG35XXH"` static `aarch64-unknown-linux-musl` và chạy được trên RG35XX H qua SSH.

---

## Phase 1: Khởi tạo Cargo Workspace, `ic-protocol` & PC Host MVP (`ic-pc`)
> **Mục tiêu**: Có sẵn thư viện giao thức dùng chung và PC Host tạo được tay cầm Xbox 360 ảo trên Windows.

- [x] Khởi tạo Git repo + Cargo Workspace với 3 crate: `ic-protocol`, `ic-handheld`, `ic-pc`.
- [x] Implement `ic-protocol`:
  - [x] Structs + encode/decode nhị phân (không dùng `serde` nặng hoặc dùng fixed-byte manual encode) theo [docs/PROTOCOL.md](PROTOCOL.md).
  - [x] Unit tests kiểm tra serialize/deserialize, endianness, và out-of-order `seq`.
- [x] Implement `ic-pc` (CLI MVP):
  - [x] UDP Discovery responder (port `45890`) + UDP Data server (port `45891`).
  - [x] Kết nối ViGEmBus qua `vigem-client`, tự động cắm/rút `Xbox360Wired` khi client connect/timeout.
  - [x] Đăng ký notification callback nhận rung (`large_motor`, `small_motor`) từ ViGEmBus và gửi `RUMBLE_CMD` về client.
  - [ ] Viết tool/test giả lập gửi gói UDP trên localhost để test trên `joy.cpl` / `hardwaretester.com/gamepad` ngay cả khi chưa chạm vào RG35XX H.

**Tiêu chí nghiệm thu**:
- Chạy `ic-pc`, test bằng giả lập gói tin -> Windows nhận tay cầm Xbox 360 trong `joy.cpl`, nút & cần analog phản hồi mượt, test rung in ra log gói `RUMBLE_CMD` gửi đi.

---

## Phase 2: Handheld Client MVP (`ic-handheld`) — Đọc `evdev` & Gửi UDP
> **Mục tiêu**: Cầm RG35XX H điều khiển trực tiếp game PC qua Wi-Fi với độ trễ thấp.

- [x] Implement auto-detect thiết bị gamepad trong `/dev/input/event*` (dùng crate `evdev`).
- [x] Implement mapping nút & trục analog theo kết quả Phase 0 (`mapping.toml` mặc định cho RG35XX H).
- [x] Implement chuẩn hóa analog stick (calibration tự động tâm cần + radial deadzone + đảo trục Y cho khớp XInput).
- [x] Implement UDP Discovery client (tự tìm PC trong LAN, có hỗ trợ tham số `--host <IP>` khi cần).
- [x] Gửi `INPUT_STATE` ngay khi có thay đổi trạng thái + heartbeat 50 ms.
- [x] Hỗ trợ nóng (hotkey) cơ bản:
  - [x] `Menu + Start` (giữ 1.5s): Thoát app an toàn.
  - [x] `Menu + Y`: Đổi qua lại Xbox layout <-> Nintendo layout.

**Tiêu chí nghiệm thu**:
- Chạy `ic-handheld` trên RG35XX H (qua SSH) và `ic-pc` trên Windows -> tự tìm thấy nhau, chơi thử game PC hoặc test trên `hardwaretester.com/gamepad` đủ mọi nút, 2 cần analog, độ trễ thấp, không kẹt nút khi tắt đột ngột.

---

## Phase 3: Hệ thống Rung (Rumble Engine) & Failsafe
> **Mục tiêu**: Cảm giác rung chân thực, phân biệt rung mạnh/nhẹ và tuyệt đối không bị kẹt rung.

- [x] Thiết kế trait `RumbleBackend` với 2 implementation:
  - [x] `SysfsPwmBackend` cho `/sys/class/power_supply/axp2202-battery/moto` (thread Software PWM 40–50 Hz, deadband + công thức trộn `large_motor` & `small_motor`).
  - [ ] `EvdevFfBackend` (nếu kernel hỗ trợ `FF_RUMBLE`).
- [x] Implement **Rumble Watchdog** (tự tắt sau 500 ms không có tín hiệu).
- [x] Implement `Drop` guard + signal handler (`SIGINT`/`SIGTERM`) đảm bảo luôn tắt motor khi thoát.
- [x] Hỗ trợ chỉnh mức rung trực tiếp trên máy: `Menu + L1/R1` (0%, 25%, 50%, 75%, 100%) + rung nhẹ phản hồi khi đổi mức.
- [ ] Kiểm thử rung thực tế bằng tool test rung trên Windows và game thực tế (ví dụ: đua xe / hành động có rung mạnh & nhẹ khác nhau).

**Tiêu chí nghiệm thu**:
- Test rung trên `hardwaretester.com/gamepad` và game PC hoạt động nhạy; ngắt đột ngột `ic-pc` hoặc rút Wi-Fi trong khi đang rung -> motor tự tắt trong vòng <= 0.5 giây.

---

## Phase 4: Đóng gói ứng dụng muOS (`.muxapp`), HUD & Tiết kiệm pin
> **Mục tiêu**: Mở app trực tiếp từ menu **Applications** trên muOS như app native, có màn hình trạng thái gọn đẹp và tự tắt màn hình tiết kiệm pin.

- [ ] Xây dựng giao diện HUD gọn nhẹ trên màn hình 640×480 (framebuffer hoặc SDL2 tích hợp sẵn trên muOS):
  - [ ] Hiển thị trạng thái: Đang tìm PC / Đã kết nối (`PC Name`, `IP`, `Ping ms`).
  - [ ] Hiển thị % Pin, Layout hiện tại (Xbox/Nintendo), Mức rung (%).
  - [ ] Danh sách hotkey nhắc nhanh.
- [x] Implement quản lý đèn nền màn hình (tự giảm/tắt backlight sau 15s khi đã kết nối; nhấn `Menu + Select` để bật/tắt thủ công; luôn khôi phục độ sáng gốc khi thoát).
- [x] Tạo bộ file đóng gói muOS trong `packaging/muos/`:
  - [x] `mux_launch.sh` (có `trap` tắt motor & khôi phục độ sáng).
  - [x] `mux_launch.ini` + icon app.
  - [x] Script `scripts/build-muxapp.ps1` tự động cross-compile + đóng gói thành `IController.muxapp`.
- [ ] Cài thử qua **Archive Manager** trên RG35XX H và chạy không cần SSH.

**Tiêu chí nghiệm thu**:
- Mở `IController` từ menu Applications của muOS -> tự kết nối PC -> tắt màn hình chơi mượt -> giữ `Menu + Start` quay lại menu muOS bình thường, độ sáng và âm thanh/nút muOS không bị lỗi.

---

## Phase 5: PC System Tray UI, Cấu hình & Đa tay cầm
> **Mục tiêu**: Trải nghiệm người dùng hoàn chỉnh trên Windows (chạy nền ở khay hệ thống, cấu hình dễ dàng).

- [ ] Thêm **System Tray icon** trên Windows (chạy ngầm, hiện thông báo khi tay cầm kết nối/ngắt kết nối, nút Exit / Settings).
- [ ] Thêm cửa sổ cài đặt nhẹ (`egui` hoặc web UI local):
  - [ ] Xem danh sách tay cầm đang kết nối (tối đa 4 tay cầm), % pin, ping (ms).
  - [ ] Nút **Test Rumble** ngay trên UI PC.
  - [ ] Chỉnh Deadzone, chọn giả lập Xbox 360 hoặc DualShock 4, lưu cấu hình vào `config.toml`.
  - [ ] Tùy chọn "Khởi động cùng Windows" & tự tạo rule Windows Firewall (UDP `45890–45891`).

---

## Phase 6 (Mở rộng tương lai): Hỗ trợ kết nối qua dây USB
> **Mục tiêu**: Chơi không cần Wi-Fi / độ trễ ~1 ms khi cắm dây USB-C.

- [ ] Tận dụng trait `Transport` đã tách từ đầu.
- [ ] Nghiên cứu & chọn phương án USB ổn định nhất trên bản muOS mục tiêu:
  - Phương án A: Chạy UDP/TCP qua **USB Networking / ADB forward** (ít rủi ro kernel nhất, giữ nguyên toàn bộ giao thức & rung).
  - Phương án B: **Linux USB HID Gadget (`g_hid`)** (cắm vào là nhận tay cầm không cần app PC, nhưng phụ thuộc kernel config của muOS và phức tạp hơn ở phần Force Feedback).
- [ ] Thêm chuyển đổi tự động: phát hiện USB -> ưu tiên USB; rút dây -> chuyển mượt sang Wi-Fi.
