# Custom Capes (Horizon WASM)

Port đầy đủ (clean-room WebAssembly `mod.wasm`, API `0.2`) từ **Custom Capes 4.1.0** sang **Horizon** (`https://github.com/rdbtCVS/horizon`). Không dùng native mixins hay binary `.so`/`.dll`.

## Tính năng

### 1. Hệ thống Áo Choàng (Custom Capes) & Vật lý Vải 3D
- **2 chế độ mô phỏng**:
  - **Cloth Physics**: Lưới vải Verlet 11x17 (`187` điểm) với lò xo cấu trúc, chéo, uốn, xoay theo khung thân, va chạm thân/tay/chân/cưỡi, xử lý quay gắt & dịch chuyển tức thời.
  - **Classic Stick**: Mô phỏng xương sống 16 điểm nhẹ nhàng.
- **6 Dáng áo choàng (`CapeShape`)**: `Classic`, `Tattered`, `Pointed`, `Short`, `Royal` (kéo dài `1.45x`), `Tassels` (tua rua).
- **4 Chất liệu (`CapeMaterial`)**: `Cloth`, `Silk`, `Leather`, `Chainmail`.
- **Hiệu ứng môi trường & trang trí**:
  - Ánh sáng phát sáng (`Glow` tự phát hiện pixel sáng hoặc file `_glow.png`), ánh sáng phù phép (`Enchanted Glint`), vệt chuyển động (`Motion Trail`), độ sờn rách (`Wear`).
  - Phản ứng mưa/nước (`CapeWet`), giọt nước & hơi nóng Nether/cháy (`CapeFx`), âm thanh vỗ nhẹ dùng âm thanh vanilla (`CapeSounds`), 9 loại hạt (`souls, embers, soul_fire, snow, sparkles, hearts, notes, magic, glow`).
  - Hỗ trợ cánh **Elytra** mang họa tiết áo choàng (`elytra_cape_wings`).
  - Hỗ trợ ảnh tĩnh **`.png`** và ảnh động **`.gif`**, kèm texture theo trạng thái (`_sneak`, `_sprint`, `_glide`, `_swim`, `_hurt`).
  - Pipeline texture lai tối ưu cho Horizon WASM: 6 áo choàng built-in & mask phát sáng nạp qua `register_runtime_sprites` (`TextureAtlas::Gui`), còn texture cục bộ `.png`/`.gif` và sprite trạng thái patch động qua slot `horizon/modimage` (`ClientHost::mod_image`).

### 2. 7 Tiện ích WASM đi kèm
1. **Smooth Zoom**: Giữ phím `C` để phóng to (`1.5x..50x`, mặc định `4x`), lăn chuột điều chỉnh zoom, làm mượt log-exponential và tự giảm độ nhạy chuột theo `1/zoom`.
2. **Custom Crosshair**: 8 kiểu tâm (`Cross, Dot, Circle, T, X, Square, Arrow, Diamond`), tùy chỉnh kích thước, khoảng hở, độ dày, chấm giữa, viền, màu ARGB.
3. **Waypoints**: Tối đa 500 điểm đánh dấu, tự tạo waypoint khi chết, quy đổi Overworld <-> Nether (`8x`), cột sáng beacon 3D, khung kim cương & vòng xoay, nhãn 3D, la bàn & mũi tên chỉ hướng trên HUD.
4. **Custom Block Outline**: Viền block 3D tùy màu/độ dày (`1..5`), tô mặt bán trong suốt, tự phát hiện 11 loại quặng (`coal, iron, copper, gold, redstone, lapis, diamond, emerald, quartz, ancient_debris, other`).
5. **Low Fire Overlay**: Hạ thấp/đổi màu lửa che màn hình góc nhìn thứ nhất theo công thức `(100 - height) * 0.005`.
6. **Photo Mode & Camera Tilt**: Phím `P` bật camera tách rời quay quanh người chơi (bán kính tối đa `8.0` block), nghiêng góc máy `-30..30°`, zoom `1..4x`, ẩn HUD, lưới 1/3 và bộ lọc màu.
7. **Nametag Badge**: Gắn huy hiệu trên bảng tên người chơi đang mang áo choàng.

---

## Cài đặt Texture Áo Choàng Cá Nhân
Đặt file `.png` hoặc `.gif` vào thư mục dữ liệu của game:
```text
<game_dir>/horizon-mod-data/custom_capes_hzn/capes/
```
Hỗ trợ đặt thêm file trạng thái cạnh file chính:
- `<ten>_sneak.png`
- `<ten>_sprint.png`
- `<ten>_glide.png`
- `<ten>_swim.png`
- `<ten>_hurt.png`
- `<ten>_glow.png` (mask phát sáng)

Mở kho áo choàng trong game: nhấn phím `K`, nút **Capes** ở Pause/Title menu, hoặc gõ lệnh `/capes`.

## Lệnh Client
- `/capes` — Mở giao diện Wardrobe
- `/capes list` — Liệt kê áo choàng khả dụng
- `/capes equip <id>` — Trang bị áo choàng
- `/capes shape <classic|tattered|pointed|short|royal|tassels>` — Đổi dáng
- `/capes material <cloth|silk|leather|chainmail>` — Đổi chất liệu
- `/capes player <ten> <id|clear>` — Gán áo choàng cho người chơi khác cục bộ
- `/capes reload` — Tải lại thư mục `capes/`
- `/capes photo` — Bật/tắt Photo Mode
- `/capes zoom <factor>` — Đặt mức zoom mặc định
- `/wp add <ten>` / `/wp list` / `/wp remove <ten>` / `/wp toggle` / `/wp clear` — Quản lý Waypoints

## Build trên GitHub Actions (Không build trên máy cục bộ)
Workflow `.github/workflows/build-wasm.yml` tự động:
1. Clone `https://github.com/rdbtCVS/horizon` (mặc định commit `f1bb66f353cf67f2aa4665293fc75c8d91186fc7`, tương thích trực tiếp với bản Horizon `0.2` Nightly `f1bb66f` và forward-compatible với các bản mới hơn).
2. Cài Rust toolchain từ `tools/ci/rust-version` (`1.99.1`) cùng `rust-src` và `wasm32-unknown-unknown`.
3. Chạy `cargo test --lib` trên pure-Rust unit tests.
4. Build `cargo-horizon-mod`, stage crate vào workspace Horizon để đóng gói `custom_capes_hzn.hmod` bằng `cargo horizon-mod build --wasm`, kiểm tra với `cargo horizon-mod check --json` và tải lên GitHub Artifact.

## Bản quyền & Tài sản sạch (Clean-Room)
Toàn bộ mã nguồn Rust và tài sản (`icon.png`, 6 áo choàng mặc định, bản dịch) được viết mới 100% theo giấy phép **MIT**, không sao chép bất kỳ tệp tài nguyên bản quyền nào từ bản gốc.
