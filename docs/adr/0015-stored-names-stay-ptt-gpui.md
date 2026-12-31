# 改名 FlowPTT 後，存在電腦上的名稱還是 `ptt-gpui`

v0.2.0 起產品叫 FlowPTT，執行檔是 `flowptt.exe`。v0.1.0 已經公開發布，有人的電腦上存了東西，所以下面這些名稱不跟著改：

- 設定、SSH 主機金鑰和紀錄檔的資料夾：`%APPDATA%\ptt-gpui`、`%LOCALAPPDATA%\ptt-gpui`（紀錄檔本身改叫 `flowptt.log`）
- Windows 認證管理員裡密碼的名稱，結尾是 `.ptt-gpui`（[ADR 0005](0005-a-saved-password-belongs-to-an-address.md)）
- 單一執行個體的名字（[ADR 0007](0007-one-window-per-launch-mode-through-a-win32-mutex-and-pipe.md)）：新舊版本用同一份設定檔，所以也要認得彼此
- 錄製檔的第一行 `ptt-gpui-recording 1`

只換名稱不搬資料，升級的人會看到設定回到預設、密碼不見，SSH 也會重新信任第一把看到的主機金鑰。要改就要連搬家一起做。

`docs/validation/` 的原始紀錄和驗證報告裡過去的測試結果也保留當時的名稱。
