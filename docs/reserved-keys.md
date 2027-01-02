# 保留鍵清單

以下按鍵**不會**送給**站台**（讀文章時用來捲**長頁**的鍵見 [`crates/flowptt/src/keys.rs`](../crates/flowptt/src/keys.rs) 的 `scroll_key`）：

| 鍵 | 給誰用 |
| --- | --- |
| `Alt+F4`、`Alt+空白鍵`、`Alt+Tab`、`Win` 鍵組合、`Ctrl+Esc`、`Ctrl+Shift+Esc` | Windows |
| `Shift+F10` | `gpui-kit` 的右鍵選單 |
| `Ctrl+Shift+V`、`Shift+Insert` | 貼上 |
| `Ctrl+Shift+C`、`Ctrl+Insert` | 複製選取的文字 |
| `Ctrl+Shift+L` | 進出**實況模式** |
| 其他 `Alt` 組合（包括 `Ctrl+Alt`，但打得出字的 `AltGr` 會送）、其他 `F1`～`F12`（單獨按，或加 `Shift`、`Ctrl`）、`Insert`、`Delete`、`Shift+Delete` | 還沒有人用 |
| `Ctrl+Shift` 加其他鍵 | 還沒有人用（除錯版的 `Ctrl+Shift+I` 是 `gpui-kit` 的檢查器） |
| `Ctrl+數字`、`Ctrl+符號` | 還沒有人用（縮放跟著視窗大小走，不需要快捷鍵） |
| `Ctrl+空白鍵`、`Ctrl+Enter`、`Ctrl+Backspace`、`Ctrl+Tab`、`Ctrl+Delete`、`Ctrl+方向鍵`、`Ctrl+Home`、`Ctrl+End`、`Ctrl+PgUp`、`Ctrl+PgDn` | 還沒有人用（`Ctrl+空白鍵` 不要拿來用，有些輸入法用它開關） |
| `Shift+方向鍵`、`Shift+Home`、`Shift+End`、`Shift+PgUp`、`Shift+PgDn` | 還沒有人用 |

新增快捷鍵時，請從「還沒有人用」的鍵位中挑選，使用 `cx.bind_keys` 綁定，並同步更新上表和設定視窗的「快捷鍵」分頁（[`shortcuts.rs`](../crates/flowptt/src/settings_page/shortcuts.rs)）。按鍵位元組對應定義於 [`crates/flowptt/src/keys.rs`](../crates/flowptt/src/keys.rs)，測試位於 [`crates/flowptt/tests/session/keyboard.rs`](../crates/flowptt/tests/session/keyboard.rs) 與 [`crates/flowptt/tests/keyboard_on_windows/`](../crates/flowptt/tests/keyboard_on_windows/)（`Alt+F4`、`Alt+空白鍵` 與真實 `Alt+Tab` 需人工驗證）。
