# Đặc tả giao thức nhị phân — `ic-protocol`

Giao thức được thiết kế tối giản, **nhị phân (fixed-size / zero-allocation)**, sử dụng **Little-Endian**, chạy trên **UDP** (và tái sử dụng nguyên vẹn nếu mở rộng qua USB tunnel/stream ở Phase 6).

---

## 1. Cổng mạng mặc định (Ports)

| Mục đích | Protocol | Port mặc định | Ghi chú |
| :--- | :--- | :--- | :--- |
| Discovery Broadcast | UDP Broadcast (`255.255.255.255`) | `45890` | Handheld gửi `DISCOVER_REQ`, PC trả lời `DISCOVER_ACK` kèm port dữ liệu |
| Gamepad Data & Rumble | UDP Unicast | `45891` | Song công: Handheld -> PC (Input), PC -> Handheld (Rumble/Ping) |

---

## 2. Header chung (8 bytes)

Mọi gói tin đều bắt đầu bằng header 8 bytes cố định:

| Offset | Size | Type | Field | Mô tả |
| :--- | :--- | :--- | :--- | :--- |
| `0` | 2 | `[u8; 2]` | `magic` | Hằng số `0x49, 0x43` (`"IC"`) |
| `2` | 1 | `u8` | `version` | Phiên bản giao thức hiện tại = `1` |
| `3` | 1 | `u8` | `msg_type` | Loại gói tin (xem bảng dưới) |
| `4` | 4 | `u32` | `seq` | Sequence number tăng dần (dùng để bỏ qua gói UDP đến muộn) |

### Bảng `msg_type`

| Giá trị | Tên | Chiều | Mô tả |
| :--- | :--- | :--- | :--- |
| `0x01` | `DISCOVER_REQ` | Handheld -> Broadcast | Tìm PC Host trong mạng LAN |
| `0x02` | `DISCOVER_ACK` | PC -> Handheld | PC phản hồi tên máy & port kết nối |
| `0x03` | `CONNECT_REQ` | Handheld -> PC | Yêu cầu tạo tay cầm ảo trên PC |
| `0x04` | `CONNECT_ACK` | PC -> Handheld | Xác nhận slot tay cầm (`player_index: 0..3`) |
| `0x10` | `INPUT_STATE` | Handheld -> PC | Trạng thái toàn bộ nút & trục analog (full snapshot) |
| `0x20` | `RUMBLE_CMD` | PC -> Handheld | Lệnh điều khiển motor rung |
| `0x30` | `PING` | Cả hai chiều | Đo độ trễ (RTT) và giữ kết nối (heartbeat) |
| `0x31` | `PONG` | Cả hai chiều | Phản hồi `PING` kèm timestamp gốc |
| `0xFF` | `DISCONNECT` | Cả hai chiều | Ngắt kết nối chủ động (rút tay cầm ảo & tắt rung ngay) |

---

## 3. Chi tiết Payload các gói tin chính

### 3.1. `INPUT_STATE` (`0x10`) — Tổng kích thước: 24 bytes (8 header + 16 payload)

Gửi **full-state snapshot** (idempotent): nếu rớt 1 gói UDP, gói tiếp theo ngay lập tức đồng bộ lại toàn bộ trạng thái, không bao giờ xảy ra lỗi kẹt nút.

| Offset | Size | Type | Field | Mô tả |
| :--- | :--- | :--- | :--- | :--- |
| `8` | 4 | `u32` | `client_id` | ID định danh máy handheld |
| `12` | 2 | `u16` | `buttons` | Bitmask 16 nút bấm (xem bảng bit bên dưới) |
| `14` | 1 | `u8` | `left_trigger` | L2 (`0..255`) |
| `15` | 1 | `u8` | `right_trigger` | R2 (`0..255`) |
| `16` | 2 | `i16` | `left_x` | Analog trái X (`-32768..32767`) |
| `18` | 2 | `i16` | `left_y` | Analog trái Y (`-32768..32767`, lên là dương theo chuẩn XInput) |
| `20` | 2 | `i16` | `right_x` | Analog phải X (`-32768..32767`) |
| `22` | 2 | `i16` | `right_y` | Analog phải Y (`-32768..32767`, lên là dương theo chuẩn XInput) |

#### Bảng bitmask `buttons: u16` (khớp chuẩn XInput)

| Bit | Mask | Nút Xbox 360 | Nút RG35XX H mặc định |
| :--- | :--- | :--- | :--- |
| 0 | `0x0001` | `DPAD_UP` | D-Pad Up |
| 1 | `0x0002` | `DPAD_DOWN` | D-Pad Down |
| 2 | `0x0004` | `DPAD_LEFT` | D-Pad Left |
| 3 | `0x0008` | `DPAD_RIGHT` | D-Pad Right |
| 4 | `0x0010` | `START` | Start |
| 5 | `0x0020` | `BACK` | Select |
| 6 | `0x0040` | `LEFT_THUMB` | L3 |
| 7 | `0x0080` | `RIGHT_THUMB` | R3 |
| 8 | `0x0100` | `LEFT_SHOULDER` | L1 |
| 9 | `0x0200` | `RIGHT_SHOULDER` | R1 |
| 10 | `0x0400` | `GUIDE` | Menu (nhấn nhanh) |
| 11 | `0x0800` | *(Reserved)* | — |
| 12 | `0x1000` | `A` | B (hoặc A ở Nintendo layout) |
| 13 | `0x2000` | `B` | A (hoặc B ở Nintendo layout) |
| 14 | `0x4000` | `X` | Y (hoặc X ở Nintendo layout) |
| 15 | `0x8000` | `Y` | X (hoặc Y ở Nintendo layout) |

---

### 3.2. `RUMBLE_CMD` (`0x20`) — Tổng kích thước: 14 bytes (8 header + 6 payload)

| Offset | Size | Type | Field | Mô tả |
| :--- | :--- | :--- | :--- | :--- |
| `8` | 1 | `u8` | `large_motor` | Cường độ motor nặng (`0..255`, tần số thấp) |
| `9` | 1 | `u8` | `small_motor` | Cường độ motor nhẹ (`0..255`, tần số cao) |
| `10` | 2 | `u16` | `duration_ms` | Thời gian tối đa tự tắt (`0` = dùng watchdog mặc định 500 ms) |
| `12` | 2 | `u16` | `flags` | Dự phòng (bit 0: test pulse, bit 1: force stop) |

> **Quy tắc gửi `RUMBLE_CMD` từ PC**:
> - Gửi ngay khi nhận callback từ ViGEmBus.
> - Nếu `large_motor == 0 && small_motor == 0`, gửi lặp 2 lần cách nhau 10 ms để đảm bảo lệnh tắt rung không bị mất gói UDP.
> - Nếu game giữ rung liên tục, PC gửi lặp lại mỗi `200 ms` để reset watchdog 500 ms phía handheld.

---

### 3.3. `DISCOVER_REQ` (`0x01`) & `DISCOVER_ACK` (`0x02`)

- `DISCOVER_REQ`:
  - `client_id: u32`
  - `battery_pct: u8` (`0..100`, `255` nếu không rõ)
  - `device_name_len: u8` + `device_name: [u8; N]` (UTF-8, ví dụ `"RG35XX-H"`)
- `DISCOVER_ACK`:
  - `data_port: u16` (mặc định `45891`)
  - `host_name_len: u8` + `host_name: [u8; N]` (UTF-8, ví dụ `"MY-GAMING-PC"`)

---

## 4. Quy tắc chống gói cũ & Timeout

1. **Out-of-order rejection**: Mỗi phía lưu `last_seq: u32`. Gói tin chỉ được chấp nhận nếu `(seq.wrapping_sub(last_seq)) < 0x8000_0000` và `seq != last_seq`.
2. **PC Client Timeout**: Nếu quá `3000 ms` không nhận được gói `INPUT_STATE` hoặc `PING` từ handheld -> PC tự động rút tay cầm ảo ViGEmBus (tránh giữ nút bị kẹt trong game).
3. **Handheld Rumble Timeout**: Nếu quá `500 ms` kể từ gói `RUMBLE_CMD` cuối cùng (hoặc mất kết nối PC) -> handheld tự động đặt motor rung về `0`.
