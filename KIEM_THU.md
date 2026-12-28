# UpVang cho Windows x64

## Nguồn và phạm vi

- Mã gốc [ModX 2.6.2 Beta](https://github.com/Vhju0404/modx-autoupsmpro/tree/2f440d0eade4ad783c9b0d1aba99188d95503afe) và gói ModX_HTeam_AutoUpSMPro_v262_Beta.zip do bạn gửi.
- Đối chiếu sáu nhóm chức năng trong ModX_Changelog(1).md và mã [Build 10](https://github.com/phongthah/modx-windows-build/tree/f4971a24a2082ad640a81c7729550b208c286a74). Các chức năng trước đây phụ thuộc cả C# và Rust được chuyển vào phiên Rust dùng chung khi chạy hiện và ẩn.
- Mã sửa nằm trong [UpVang](https://github.com/phongthah/UpVang). Quy trình build chép các tệp trong `overlay/` lên mã gốc tại commit cố định. Biên dịch lại trình quản lý Go và engine Rust. Sáu thư viện của phần hiển thị nằm ngoài kho mã gốc nên giữ nguyên `game/nro-client.exe` và 2.821 tệp tài nguyên từ ZIP. Không ghép EXE v254.
- Phạm vi kiểm tra gồm luồng khởi động trình quản lý, giao diện và lưu cấu hình, lịch, logic chiến đấu, hành trang, cửa hàng, di chuyển và bộ kiểm thử tự động của dự án. Chưa kiểm toán toàn bộ mã nhị phân đóng của cửa sổ game.

## Các điểm sửa và cách đối chiếu

| Phần | Điều đã xử lý | Thử nghiệm |
|---|---|---|
| Hẹn giờ | Thêm Hẹn giờ mở tab vào Tài Khoản, lưu lịch theo giờ địa phương. Dùng luồng khởi chạy và cấu hình đã lưu. Bỏ qua tài khoản tắt hoặc đang chạy. | Chọn theo tài khoản, lặp hằng ngày, khởi động lại cùng phút, đổi và hủy lịch, lỡ phút, lỗi lưu, nhiều lần kiểm tra đồng thời. |
| KS vàng | Dùng điều kiện đối thủ đang đánh và ngưỡng HP lớn hơn 0. Ghi nhớ trang bị gốc, chờ thay đổi trên người, ưu tiên khớp ID và chỉ số. Nếu món duy nhất đổi chỉ số vẫn có thể khôi phục. Giữ đồ KS khỏi vứt, bán và cất tự động. | Avatar 682, đối thủ đứng yên và bắt đầu đánh, hết thời gian KS, chỉ số thay đổi, túi đầy rồi có chỗ, món trùng, đổi ô trước khi xác nhận bán. |
| Vứt đồ | Giữ ID 0, lọc trùng và ID sai. Xếp hàng phản hồi. So lại ô, ID, chỉ số và điều kiện bảo vệ trước khi xác nhận. Chờ cập nhật túi, thử lại khi mất phản hồi. Chặn nhặt lại món mình vừa vứt. | 240 chu kỳ trong 4 giờ mô phỏng, cả ô biến mất hoặc giảm số lượng, phản hồi trễ và trùng, đổi món trong ô, SKH. |
| TĐLT | Khi bộ đếm đã hết, cờ tự đánh cũ không ngăn gia hạn. Dùng món trong túi trước. Ưu tiên capsule đặc biệt tới Đảo Kame, gặp Santa. Chỉ chọn gói 22 ngọc thường. Chờ vật phẩm và bộ đếm mới, tạm hoãn nếu chưa xác nhận. | ID 521, 1523, 1524, 0 phút, gói sai giá hoặc sai loại tiền, cửa hàng trực tiếp và menu trung gian, dữ liệu thiếu, túi đầy có món cạn phút, chọn capsule 194. |
| Thỏi vàng | Đồng bộ ngưỡng bắt đầu từ 37 triệu trở lên. Mốc này không dừng một đợt đã bắt đầu. Mỗi lần chờ vàng giảm và số thỏi tăng. Kiểm tra giá tại Santa và khả năng nhận đồ. | Mốc 100 triệu, số dư 111 triệu, mua 3 thỏi giá 37 triệu. Kiểm tra ranh giới 37.000.000 và 36.999.999. |
| Chạy lâu | Tách trường hợp máy chủ từ chối khỏi mất phản hồi. Bán hoặc cất đồ bị kẹt có giới hạn số lần thử trên từng ô và 30 giây chờ tiến triển, sau đó nhường lại luồng farm. | Mô phỏng bán lặp ô không đổi và kiểm tra mã xử lý hết thời gian. |

## Kết quả xác minh

- [Windows x64, lần chạy 52343819722](https://github.com/phongthah/UpVang/actions/runs/52343819722) đã biên dịch hai EXE từ commit `4cbec28`. Cả 84 bài Rust và 7 gói Go có kiểm thử đều đạt. Engine chạy thành công bài tự kiểm tra tuyến bản đồ 5 đến 10.
- Đã mở EXE quản lý trên Windows ở chế độ không mở trình duyệt và khay hệ thống. Kiểm tra API lịch, nội dung giao diện và lưu đọc lại ID 0, 225, 682, ngưỡng 100 triệu qua HTTP nội bộ. Các tệp dữ liệu thử không nằm trong bản phân phối.
- [Chrome, lần chạy 52344379213](https://github.com/phongthah/UpVang/actions/runs/52344379213) đã kiểm tra biểu mẫu với API giả lập, chọn riêng một trong hai tài khoản, lưu 04:00, mở lại và hủy. Đã xác nhận giá trị gửi từ các ô KS, TĐLT, vứt đồ và mốc vàng.
- Hai bài kiểm tra cũ về loại tiền và một tình huống mua khi chỉ có 5 ngọc đã được điều chỉnh theo quy tắc mua đúng gói 22 ngọc. Đây là thay đổi hành vi so với v262 gốc.
- Gói EXE trung gian tải từ GitHub có SHA-256 `089e23f86417f5ac90e18239e036dfa7d2fdf1ce739e9cf6435532156e943861`. Xem SHA256.txt trong gói hoàn chỉnh để đối chiếu ba EXE.

## Giới hạn khi sử dụng

Các tình huống game dùng trạng thái và phản hồi mô phỏng. Chưa đăng nhập máy chủ thật, chưa mua hay vứt đồ thật, chưa chạy cửa sổ game trên máy của bạn và chưa treo nhiều giờ theo thời gian thực. Không thể kết luận mọi lỗi đã hết. Mạng, thay đổi từ máy chủ, giá cửa hàng và trạng thái túi đều có thể ảnh hưởng kết quả. Nếu ngắt phiên giữa lúc đổi trang bị, hãy kiểm tra lại trang bị khi đăng nhập. Nên thử một tài khoản trước và chỉ chọn ID có thể bỏ.
