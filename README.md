# FlowPTT

Windows 11 上的 PTT BBS 客戶端，使用 Rust 與 [GPUI](https://www.gpui.rs/) 開發。

> **開發中說明**
> - 第一版為 MVP，後續可能會不斷改版。
> - 目前仍在功能測試階段，UI / UX 尚未打磨，介面會比較陽春一點。
> - 應用程式圖示為暫定，之後會調整。

## 截圖預覽

| ANSI 進板頁面 | 看板列表 |
| :---: | :---: |
| ![進板頁面](docs/validation/v02-replay-windows-150-gossiping-entry-art.png) | ![看板列表](docs/validation/v02-replay-windows-150-board-list.png) |

| 設定頁 | 站台清單 |
| :---: | :---: |
| ![設定頁](docs/validation/v08-bbs-app-settings-windows-200.png) | ![站台清單](docs/validation/v08-bbs-app-site-list-windows-200.png) |

## 功能特色

- **原汁原味 BBS 畫面**：完整 80×24 顯示，支援 16 色、雙色字與無縫框線；內附更紗等寬黑體 TC，可切換系統等寬字型與 PCMan / VGA / Campbell 三套色盤。
- **文章接成一長頁**：看文章時一路往下捲就能看完，自動向站台接續下一頁。
- **直接看圖與 GIF**：文章與推文裡的 Imgur、MEEE、X、urusai 圖片網址會直接顯示，GIF 會自動播放，圖片不寫入硬碟。
- **X 貼文預覽**：X 貼文的網址下面會顯示作者、內文、圖片或影片封面。內容由第三方的 FxTwitter 提供，它會看到你的 IP 和開了哪則貼文；不想要就在「設定 → 圖片」關掉。
- **實況模式**：一鍵切換成置頂推文視窗，定時自動更新新推文，並在底部直接輸入送出推文。
- **原生輸入與剪貼簿**：支援微軟注音游標處組字、點擊網址開啟瀏覽器、滑鼠拖曳複製，以及長文分段貼上。
- **程式更新**：從 GitHub Releases 下載的版本會在背景檢查並下載新版，結束程式時換上，不會中斷連線。
- **多站台與安全連線**：支援 WebSocket（`wss://`）與 SSH，密碼可選擇存於 Windows 認證管理員（絕不寫入設定檔或紀錄檔），並提供選用式自動登入。

## 快速開始

### 取得執行檔

- **下載最新版**：到 [GitHub Releases](https://github.com/crytropy/FlowPTT/releases/latest) 下載 zip，解壓後直接執行 `flowptt.exe`。需要 [Microsoft Visual C++ 執行階段（x64）](https://aka.ms/vs/17/release/vc_redist.x64.exe)；執行檔沒有簽章，Windows SmartScreen 可能會跳警告。
- **試尚未發布的版本**：到 GitHub Actions 的 CI 執行結果下載 `flowptt-windows` artifact。
- **從原始碼編譯**（需安裝 Rust，版本見 [`rust-toolchain.toml`](rust-toolchain.toml)）：

```powershell
cargo build --locked --release -p flowptt
```

執行檔會產生在 `target\release\flowptt.exe`。

### 基本使用

直接開啟 `flowptt.exe` 就會連上預設**站台**（PTT）。點擊狀態列右側的「設定」圖示可調整字型、色盤、圖片顯示、**實況模式**、多**站台**與密碼／自動登入設定。

### 程式更新

從 GitHub Releases 下載的 `flowptt.exe` 會在開程式時和之後每 24 小時，向 GitHub Releases 檢查並下載新版。全程不跳視窗，結束程式時才換上，下次打開就是新版。

- **想馬上換**：新版下載好以後，狀態列右側會出現「更新至 vX.Y.Z」。按下去會換上新版並重新開啟；還連著站台時會先問一次。
- **開關**：「設定 → 程式更新」的「自動檢查並下載新版」，預設開。GitHub 看得到你的 IP 和檢查的時間。關掉以後還是可以在同一頁按「檢查更新」。
- **不能做程式更新時**：程式要放在可以寫入的資料夾，放在 `C:\Program Files` 之類的地方就只能自己下載。「設定 → 程式更新」會寫出原因。
- **從 v0.2.0 或更早的版本**：那些版本沒有這個功能，要手動下載最後一次，解壓後蓋掉舊的檔案。設定和存的密碼都會留著。
- 自己編譯的和 CI 的 `flowptt-windows` 不會自己做程式更新。

### 常用快捷鍵

| 快捷鍵 | 說明 |
| --- | --- |
| 滾輪、`↑`/`↓`、`PgUp`/`PgDn`、空白鍵 | 在文章中捲動閱讀 |
| `Ctrl+Shift+L` | 開啟／離開實況模式 |
| `Ctrl+Shift+C` / `Ctrl+Insert` | 複製選取的文字 |
| `Ctrl+Shift+V` / `Shift+Insert` | 貼上文字 |
| `Alt+F4` | 關閉視窗 |

> `Ctrl+C`、`Ctrl+V`、`Ctrl+Q` 等一般快捷鍵會直接送給站台，不影響 PTT 原有操作。

## 設定與紀錄檔位置

- **設定檔**：`%APPDATA%\ptt-gpui\settings.toml`
- **錯誤紀錄**：`%LOCALAPPDATA%\ptt-gpui\flowptt.log`

## 專案文件

- 專案規格：[`docs/spec.md`](docs/spec.md)
- GPUI 驗證報告與數據：[`docs/validation-report.md`](docs/validation-report.md)
- 架構決策紀錄（ADR）：[`docs/adr/`](docs/adr/)
- 發版步驟：[`docs/releasing.md`](docs/releasing.md)

## 字型與授權

- 內附字型：[更紗等寬黑體 TC](https://github.com/be5invis/Sarasa-Gothic) v1.0.44（SIL OFL 1.1）
- 第三方授權：發布的 zip 附 `THIRD-PARTY-LICENSES.txt`，產生方式見 [`docs/third-party-licenses.md`](docs/third-party-licenses.md)
- 專案授權：[MIT](LICENSE-MIT) 或 [Apache-2.0](LICENSE-APACHE) 雙授權
