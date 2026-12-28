# UpVang

Bản riêng của ModX v2.6.2 Beta cho Windows x64. Xem [hướng dẫn](HUONG_DAN.txt) và [kết quả kiểm tra](KIEM_THU.md). Không đưa tài khoản hoặc dữ liệu đăng nhập vào kho.

## Tạo lại bản chạy

1. Chạy Windows x64 ở mục Actions. Quy trình lấy mã Vhju0404/modx-autoupsmpro tại commit `2f440d0eade4ad783c9b0d1aba99188d95503afe`, chép các tệp trong `overlay/` rồi kiểm thử và biên dịch trình quản lý Go cùng engine Rust.
2. Tải artifact UpVang-engine-manager.zip sau khi chạy thành công. Artifact này chỉ chứa hai EXE được build. Cần ZIP gốc v262 của nhà phát triển để đưa vào cửa sổ game và tài nguyên.
3. Tại thư mục dự án, đặt hai ZIP cạnh package.py rồi chạy lệnh dưới đây bằng Python 3. Script kiểm tra SHA-256 gói gốc, cấu trúc PE x64 và nội dung từng tệp sau khi nén. Chọn tên đầu ra chưa tồn tại.

```console
python package.py ModX_HTeam_AutoUpSMPro_v262_Beta.zip UpVang-engine-manager.zip UpVang_v262_Win64.zip
```

Bản giao kèm cuộc trò chuyện đã có đủ ba EXE. SHA-256 của ZIP hoàn chỉnh là `4ffa29c7719a8636ae06a4387a7935dfc47656ae439ccb838e96e387456adab2`. Các lần đóng gói khác có thể có giá trị khác do thời gian tạo tệp.
