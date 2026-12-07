# Hướng dẫn sử dụng IController (RG35XX H + muOS -> Tay cầm PC)

Tài liệu này hướng dẫn từng bước cách cài đặt và sử dụng **IController** để biến máy chơi game **Anbernic RG35XX H** chạy **muOS** thành tay cầm Xbox 360 không dây cho máy tính Windows (hỗ trợ đầy đủ rung).

---

## 1. Chuẩn bị file

Sau khi build (hoặc tải bản release), bạn sẽ có 2 file:
1. **Trên Windows PC**: `target\release\ic-pc.exe`
2. **Trên RG35XX H (muOS)**: `dist\IController.muxapp`

---

## 2. Cài đặt trên máy tính (Windows)

1. Mở `ic-pc.exe`.
2. Nếu Windows Firewall hiện bảng hỏi quyền truy cập mạng (Private/Public network), hãy bấm **Allow access** để PC nhận tín hiệu UDP (`45890`, `45891`) từ RG35XX H.
3. **Kiểm tra driver ViGEmBus**:
   - Nếu máy tính đã cài ViGEmBus, giao diện sẽ báo màu xanh: **`● ViGEmBus Driver: Đã sẵn sàng`**.
   - Nếu máy tính **chưa có** ViGEmBus, giao diện sẽ báo đỏ kèm nút **`Tải & Cài đặt ViGEmBus tự động`**. Bạn chỉ cần bấm nút này, chờ tải và bấm **Yes** ở hộp thoại UAC của Windows — app sẽ tự cài và kết nối lại ngay.

---

## 3. Cài đặt trên RG35XX H (muOS)

1. Kết nối thẻ nhớ RG35XX H vào PC (hoặc chép qua mạng/MTP/SSH).
2. Chép file `IController.muxapp` vào thư mục **`Archive`** trên thẻ nhớ muOS.
3. Lắp thẻ nhớ lại vào RG35XX H và bật máy.
4. Kết nối **Wi-Fi** trên RG35XX H (vào **Config -> Network**) **cùng mạng LAN** với máy tính Windows.
5. Vào **Applications -> Archive Manager**, chọn **`IController.muxapp`** và bấm cài đặt.
6. Sau khi cài xong, quay lại **Applications** bạn sẽ thấy ứng dụng **`IController`**.

---

## 4. Kết nối và sử dụng

1. **Trên Windows PC**: Mở `ic-pc.exe`.
2. **Trên RG35XX H**: Mở **Applications -> IController**.
   - Lúc này RG35XX H sẽ tự động phát tín hiệu tìm PC trong mạng LAN.
3. **Trên giao diện `ic-pc.exe`**:
   - Mục **Máy RG35XX H tìm thấy trên mạng LAN** sẽ hiện tên máy (`RG35XX-H`), địa chỉ IP và % pin.
   - Bấm **`Chọn & Bắt đầu`** ở máy bạn muốn kết nối.
   - PC sẽ tạo tay cầm Xbox 360 ảo (**Player 1**..**Player 4**), đồng thời RG35XX H sẽ rung nhẹ 1 nhịp để báo đã kết nối thành công!
   - Bạn có thể bấm **`Test Rung`** trên PC để kiểm tra motor rung, hoặc mở `Win + R` -> `joy.cpl` / vào `https://hardwaretester.com/gamepad` để test toàn bộ nút & 2 cần analog.
4. **Tiết kiệm pin khi chơi**:
   - Sau **15 giây** kết nối thành công, màn hình RG35XX H sẽ **tự động tắt đèn nền** để tiết kiệm pin (bạn vẫn chơi bình thường).

---

## 5. Bảng phím tắt trên RG35XX H (Hotkeys)

| Tổ hợp phím | Chức năng |
| :--- | :--- |
| **Giữ `Menu + Start` (1.5 giây)** | Thoát IController, tự động tắt rung, bật lại màn hình và quay về menu muOS |
| **`Menu + Select`** | Bật / Tắt đèn nền màn hình thủ công |
| **`Menu + Y`** | Đổi qua lại **Xbox Layout** (A/B, X/Y theo chuẩn Xbox) ↔ **Nintendo Layout** (giữ nguyên mặt chữ trên máy) |
| **`Menu + R1`** | Tăng độ mạnh rung (+25%, tối đa 100%) |
| **`Menu + L1`** | Giảm độ mạnh rung (-25%, tối thiểu 0%) |

---

## 6. Xử lý sự cố thường gặp

- **PC không tìm thấy RG35XX H trong danh sách Scan**:
  - Kiểm tra 2 máy có đang dùng **cùng một mạng Wi-Fi/LAN** không (tránh bật Guest Wi-Fi hoặc AP Isolation trên router).
  - Kiểm tra Windows Firewall đã cho phép `ic-pc.exe` ở cả mạng Private/Public chưa.
  - Bấm nút **`Scan lại`** trên giao diện PC.
- **Game không nhận tay cầm**:
  - Đảm bảo trạng thái trên `ic-pc.exe` là **`● ViGEmBus Driver: Đã sẵn sàng`** và tay cầm đã hiện ở mục **Tay cầm đang hoạt động (`Player 1`)**.
  - Kiểm tra trong `joy.cpl` (nhấn `Win + R`, gõ `joy.cpl`, Enter) xem có mục `Controller (XBOX 360 For Windows)` chưa.
- **Mất kết nối đột ngột khi đang rung**:
  - Không cần lo lắng: `ic-handheld` có cơ chế **Watchdog 0.5 giây** và `trap` trong `mux_launch.sh`, motor rung sẽ tự động ngắt sau tối đa 0.5 giây.
