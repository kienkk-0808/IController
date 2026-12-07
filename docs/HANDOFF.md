# Hướng dẫn tiếp tục phát triển trên máy khác (Handoff Guide)

Tài liệu này giúp bạn chuyển thư mục `IController` sang một máy tính khác và bắt đầu code ngay từ **Phase 0 / Phase 1** mà không mất ngữ cảnh.

---

## 1. Cách mang dự án sang máy mới

Khuyến nghị khởi tạo Git và đẩy lên GitHub/GitLab (private repo) hoặc copy nguyên thư mục `e:\IController`:

```powershell
cd e:\IController
git init
git add .
git commit -m "docs: initial architecture, protocol spec, roadmap and handoff"
```

---

## 2. Cài đặt môi trường trên máy dev mới (Windows)

### 2.1. Rust Toolchain & Cross-Compile cho RG35XX H (`aarch64-unknown-linux-musl`)
1. Cài **Visual Studio Build Tools** (Desktop development with C++) — bắt buộc để build `vigem-client` trên Windows.
2. Cài **Rust** qua `rustup`: https://rustup.rs
3. Thêm target ARM64 Linux static (`musl`) và công cụ cross-compile dễ nhất trên Windows (`cargo-zigbuild` + `zig`):

```powershell
rustup target add aarch64-unknown-linux-musl

# Cài Zig (qua winget) và cargo-zigbuild
winget install -e --id zig.zig
cargo install cargo-zigbuild
```

Sau này build cho RG35XX H từ Windows chỉ cần 1 lệnh duy nhất:
```powershell
cargo zigbuild --release --target aarch64-unknown-linux-musl -p ic-handheld
```
*(Nếu máy mới là Linux/macOS hoặc có Docker, bạn cũng có thể dùng `cross build --release --target aarch64-unknown-linux-musl`.)*

### 2.2. Driver tay cầm ảo trên Windows (ViGEmBus)
1. Tải và cài đặt **ViGEmBus** bản mới nhất (`.msi`) từ: https://github.com/nefarius/ViGEmBus/releases
2. Không cần khởi động lại (hoặc khởi động lại nếu Windows yêu cầu).
3. Kiểm tra tay cầm ảo khi test bằng cách mở `Win + R` -> gõ `joy.cpl` hoặc mở trình duyệt vào `https://hardwaretester.com/gamepad`.

---

## 3. Khảo sát phần cứng RG35XX H ở Phase 0 (Chạy qua SSH)

Trên RG35XX H (muOS):
1. Kết nối Wi-Fi cùng mạng LAN với PC.
2. Vào **Config -> Network -> Web Services -> bật SSH** (mặc định thường user `root`, mật khẩu `root`).
3. Xem IP của máy trong mục Network, sau đó SSH từ PowerShell trên PC:

```powershell
ssh root@<IP_CUA_RG35XXH>
```

4. Chạy các lệnh khảo sát sau và **lưu kết quả vào file `docs/HARDWARE_NOTES.md`** trong repo:

```bash
# 1. Xem kiến trúc CPU & phiên bản kernel/muOS
uname -a
cat /opt/muos/config/version.txt 2>/dev/null || true

# 2. Liệt kê tất cả thiết bị input (tìm tên & eventX của gamepad)
cat /proc/bus/input/devices

# 3. Kiểm tra node rung motor (PMIC axp2202 hoặc GPIO/LEDs)
ls -la /sys/class/power_supply/axp2202-battery/ 2>/dev/null || true
find /sys/class/ -iname "*moto*" -o -iname "*vibr*" -o -iname "*rumble*" 2>/dev/null

# 4. Thử rung ngắn 0.2s (nếu file moto tồn tại)
if [ -f /sys/class/power_supply/axp2202-battery/moto ]; then
  echo 1 > /sys/class/power_supply/axp2202-battery/moto
  sleep 0.2
  echo 0 > /sys/class/power_supply/axp2202-battery/moto
fi

# 5. Kiểm tra đường dẫn đèn nền (backlight) & pin
ls -la /sys/class/backlight/
cat /sys/class/power_supply/axp2202-battery/capacity 2>/dev/null || true

# 6. Kiểm tra nút & trục analog bằng evtest (thay X bằng số event của gamepad)
evtest /dev/input/event1
```

> [!TIP]
> Khi chạy `evtest`, hãy bấm lần lượt từng nút (D-Pad, A, B, X, Y, L1, L2, R1, R2, L3, R3, Select, Start, Menu) và xoay hết vòng 2 cần analog để ghi lại chính xác mã `BTN_*`, `ABS_*` và giá trị `Min`/`Max`.

---

## 4. Prompt mẫu để tiếp tục với AI Agent trên máy mới

Khi mở thư mục `IController` trên máy mới, bạn chỉ cần gửi đoạn prompt sau cho AI Agent:

> Hãy đọc các tài liệu trong `README.md`, `docs/ARCHITECTURE.md`, `docs/PROTOCOL.md`, `docs/PLAN.md` và `docs/HANDOFF.md` (cũng như `docs/HARDWARE_NOTES.md` nếu đã có).
> Chúng ta đang tiếp tục phát triển dự án **IController** (Rust workspace: `ic-protocol`, `ic-handheld` target `aarch64-unknown-linux-musl` cho RG35XX H chạy muOS, và `ic-pc` dùng ViGEmBus trên Windows).
> Hãy kiểm tra tiến độ trong `docs/PLAN.md` và bắt đầu thực hiện từ **Phase 1** (hoặc phase tiếp theo chưa hoàn thành). Cập nhật checkbox trong `docs/PLAN.md` sau mỗi bước hoàn thành.
