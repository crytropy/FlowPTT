# ptt-gpui

Windows 11 上的 PTT BBS 客戶端，使用 Rust 與 [GPUI](https://www.gpui.rs/) 開發，同時用來驗證 GPUI 在 Windows 桌面工具上的可行性與穩定度。

- 專案規格與目標見 [`docs/spec.md`](docs/spec.md)
- GPUI 各項驗證結論、截圖與數據見 [`docs/validation-report.md`](docs/validation-report.md)
- 專案用語規範見 [`GLOSSARY.md`](GLOSSARY.md)

## 截圖預覽

| ANSI 進板頁面 | 看板列表 |
| :---: | :---: |
| ![進板頁面](docs/validation/v02-replay-windows-150-gossiping-entry-art.png) | ![看板列表](docs/validation/v02-replay-windows-150-board-list.png) |

| 設定頁 | 站台清單 |
| :---: | :---: |
| ![設定頁](docs/validation/v08-bbs-app-settings-windows-200.png) | ![站台清單](docs/validation/v08-bbs-app-site-list-windows-200.png) |

## 功能特色

- **完整 80×24 格子畫面**：支援 16 色前景／背景、粗體轉亮色、反白、閃爍、雙色字左右半格獨立著色，以及無縫接合的框線字元。
- **文章接成一長頁**：讀文章時一路往下捲就能看完，快到底時程式自動跟 PTT 要下一頁接上，也能捲回去；認不出怎麼接時照原本的**頁面**顯示（見 [ADR-0011](docs/adr/0011-an-article-is-read-as-one-long-page.md)）。
- **文章裡直接看圖**：Imgur、MEEE、X、urusai 的圖片網址下面會直接顯示圖，GIF 會動；只連這四個圖床，圖不寫進硬碟（見 [ADR-0012](docs/adr/0012-pictures-come-only-from-listed-hosts-and-stay-in-memory.md)）。
- **實況模式**：在文章裡按狀態列的「實況」或 `Ctrl+Shift+L`，視窗只顯示**推文**，停在其他視窗上面，每 3 秒自己讀一次新的（1 到 60 秒可調），字級固定、照視窗寬度折行；在下面的輸入框打完按 `Enter` 就送出**推文**（見下方〈實況模式〉和 [ADR-0013](docs/adr/0013-live-mode-sends-keys-on-a-timer.md)）。
- **字型與色盤**：內附更紗等寬黑體 TC，可切換系統中全形剛好為半形兩倍寬的字型；字級支援隨視窗自動縮放或固定大小，內建 PCMan、VGA、Campbell 三套色盤。
- **加密連線與節制設計**：透過 WebSocket（`wss://`）與 Big5-UAO 連線，或透過 SSH 與 UTF-8 連線；不自動重連、不防閒置（**實況模式**更新時例外：它照時間送鍵，連線不會閒置）；自動登入預設關閉，打開後每次開程式最多登入一次。
- **只開一個視窗**：已經開著時再開一次，原本的視窗會跳到最前面，不會多開一個；連線中按關閉會先問一次（見 [ADR-0007](docs/adr/0007-one-window-per-launch-mode-through-a-win32-mutex-and-pipe.md)）。
- **原生輸入與剪貼簿**：支援 Windows 中文輸入法（IME）游標處組字、滑鼠拖曳選取複製，以及分段節流貼上。
- **多站台與密碼管理**：可管理多個**站台**設定，密碼選擇性存於 Windows 認證管理員，不寫入設定檔或紀錄檔。
- **自繪標題列**：使用 `gpui-kit` 的 `TitleBar` 繪製，拖曳、雙擊、視窗按鈕、`Win + 方向鍵` 與貼齊版面配置皆交由 Windows 處理（驗證進度見 [`docs/validation-report/03-windows-shell-and-ui.md`](docs/validation-report/03-windows-shell-and-ui.md#v-06-自繪標題列正常嗎) 的 V-06）。

## 快速開始

### 取得執行檔

- **下載正式版**：到 [Releases](https://github.com/crytropy/ptt-gpui/releases/latest) 下載 zip，解壓後直接執行 `bbs-app.exe`。需要 [Microsoft Visual C++ 執行階段（x64）](https://aka.ms/vs/17/release/vc_redist.x64.exe)；執行檔沒有簽章，Windows SmartScreen 可能會跳警告。
- **試還沒發布的版本**：到 GitHub Actions 的 CI 執行結果下載 `bbs-app-windows` artifact。
- **從原始碼編譯**（需 Rust `1.100.1`，由 [`rust-toolchain.toml`](rust-toolchain.toml) 鎖定）：

```powershell
cargo build --locked --release -p bbs-app
```

編譯完成後的執行檔位於 `target\release\bbs-app.exe`。

### 啟動方式與命令列參數

直接執行 `bbs-app.exe` 就會連上**站台**清單的第一筆（預設為 PTT）。斷線時狀態列會顯示提示，需手動按「重新連線」；若網路悄悄中斷、狀態列仍顯示「已連線」，也可以直接按「重新連線」。

| 指令 | 說明 |
| --- | --- |
| `bbs-app.exe` | 正常啟動並連線至預設**站台** |
| `bbs-app.exe --fake-page` | 顯示內建假**頁面**，不建立連線（無狀態列，仍會套用設定檔） |
| `bbs-app.exe --fake-page --try-typing` | 不連線試打字模式：輸入會回顯於假**頁面**，下方附有 `gpui-kit` 輸入框，狀態列會顯示送往**站台**的位元組；此模式可開啟「設定」與「站台」，操作的是**真實**設定檔與 Windows 認證管理員 |
| `--steady-cursor` | 可搭配上述任一模式使用，僅本次啟動關閉游標閃爍，不修改設定檔（啟用時設定頁的閃爍開關無效） |

## 設定

點擊狀態列右側的「設定」即可開啟設定頁（想在不連線的情況下試用設定頁，請用 `--fake-page --try-typing`）：

- **字型**：僅列出全形寬度剛好為半形兩倍的字型。切換字型不會改變格子大小（原因見 [ADR-0004](docs/adr/0004-chosen-fonts-are-drawn-in-the-bundled-grid.md)）。若設定檔指定的字型未安裝，會回退使用內附字型，並在設定頁與錯誤紀錄中提示。
- **字級**：預設隨視窗大小自動縮放；亦可指定固定字級，但視窗空間不足時仍會縮小，以維持完整的 80×24 **格子畫面**。
- **色盤**：`pcman`（預設）、`vga`、`campbell`（Windows 終端機色盤）。
- **游標閃爍**：預設開啟，可於設定頁關閉。
- **圖片**：位於「圖片」分頁，本文、簽名檔、推文各自選一般、迷你或不開（預設一般、不開、迷你），以及 GIF 要不要自動播放。所有**站台**共用，改了馬上生效。
- **實況**：位於「實況」分頁，**實況模式**的更新間隔（1 到 60 秒，預設 3）、**推文清單**的字級（預設 16，跟「外觀」的分開）、要不要顯示時間（預設不顯示）。**實況模式**開著時改也馬上生效，間隔從下一次更新起算。讀取太快可能會被站方限速。
- **站台**：位於「連線」分頁，詳見下方〈站台與密碼〉。

### 設定檔格式與容錯

變更會立即寫入 `%APPDATA%\ptt-gpui\settings.toml`（不含任何密碼）：

```toml
cursor_blinks = true
palette = "pcman"

[font]
family = "Sarasa Mono TC"
size = 22

[pictures]
body = "normal"
signature = "off"
comments = "small"
animate = true

[live]
seconds_between_updates = 3
font_size = 16
shows_times = false

[live.window]
x = 1500
y = 120
width = 360
height = 600

[[sites]]
connection = "websocket"
address = "wss://ws.ptt.cc/bbs"
encoding = "big5-uao"

[[sites]]
connection = "ssh"
address = "ssh://bbsu@ptt.cc"
encoding = "utf-8"
bbs_account = "myid"
auto_login = true
```

- 每次改設定都會先重讀檔案，所以另一個視窗存的、或你自己改的內容不會被蓋掉（原因見 [ADR-0009](docs/adr/0009-a-change-starts-from-the-settings-file-as-it-is-now.md)）。
- 未填寫的欄位使用預設值；未寫 `size` 即表示隨視窗自動縮放。
- `[live]` 的 `seconds_between_updates` 超出 1 到 60、`font_size` 超出 8 到 96 時，用最接近的值。
- `[live.window]` 是**實況模式**的視窗上次的位置和大小，離開**實況模式**或關視窗時才寫，還沒進過就沒有這一段。`x`、`y` 是視窗左上角在螢幕上的像素；`width`、`height` 是含標題列的大小，照 100% 的顯示比例算，所以換了比例看起來一樣大。小於 240×200 時用 240×200。刪掉這一段就回到第一次的樣子。
- `bbs_account` 和 `auto_login` 沒填或沒開就不會寫進檔案。`auto_login = true` 但沒有能用的帳號，當成沒開。
- `[[sites]]` 可設定多筆，啟動時連線至第一筆。
- **檔案不存在**：全部採用預設值。
- **整份檔案無法解析**：全部採用預設值，設定頁會標示出錯行號；下次變更設定時，原檔會更名為 `settings.broken.toml` 保留。
- **單筆 `[[sites]]` 無效**（例如 WebSocket 填了 `ws://`、SSH 沒寫帳號）：其餘設定照常套用，該筆不會出現在清單中，設定頁會標示行號；下次存檔時該筆內容仍會保留在檔案末尾。

## 站台與密碼

點擊狀態列右側的「站台」可開啟站台清單，進行新增、編輯、刪除，或按「連線」切換過去：

- 按「連線」會立即離開目前的連線，尚未貼完的文字也會丟棄；連過的**站台**會自動移到清單最前面，下次啟動即連向該**站台**。
- 連線方式可選 WebSocket 或 SSH，編碼可選 Big5-UAO 或 UTF-8，兩者可任意搭配。
- WebSocket 位址僅接受 `wss://`，不可包含帳號密碼。SSH 位址寫成 `ssh://帳號@主機[:埠]`（例如 `ssh://bbsu@ptt.cc`，埠預設 22），帳號後面不可加密碼。位址不可與清單內其他**站台**重複。
- SSH 第一次連到某個主機時，會把它的主機金鑰記在 `%APPDATA%\ptt-gpui\known_hosts`；之後金鑰不同就拒絕連線，原因寫在記錄檔（見 [ADR-0006](docs/adr/0006-ssh-trusts-the-first-host-key-and-nothing-without-a-file.md)）。
- UTF-8 **站台**上，寬度模糊的字（如 `α`、`★`、`─`）一律佔 2 格，跟 Big5-UAO 相同（見 [ADR-0008](docs/adr/0008-ambiguous-width-characters-take-two-cells.md)）。
- 編輯或刪除目前正在連線的**站台**時，現有連線不會中斷，狀態列會顯示目前實際連線位置；之後按「重新連線」才會連向清單第一筆。
- 刪除最後一個**站台**時，清單會自動補回預設的兩筆：PTT（WebSocket、Big5-UAO）和 PTT 的 SSH（`ssh://bbsu@ptt.cc`、UTF-8）。已經存過站台清單的設定檔不會自動加上 SSH 那一筆。

### 密碼管理

密碼可自由選擇是否儲存：

- 勾選「存密碼」後，密碼會存於 **Windows 認證管理員**（名稱為 `<位址>.ptt-gpui`），絕不會寫入設定檔、錯誤紀錄或錄製檔。
- **沒有打開自動登入時**：輸入帳號並看到密碼提示後，請手動點擊狀態列左側的「送出密碼」，再按 `Enter`。
- 「送出密碼」按鈕每次連線僅可使用一次，送出後即消失，重新連線才會再出現；若密碼輸入錯誤或需重送，請手動輸入或重新連線。
- > **注意**：如果是自己手動打密碼登入，「送出密碼」按鈕會一直保留在狀態列上；寫文章時若不小心按到，密碼會直接送進文章內（不會自動按 `Enter`）。
- **自動登入**（預設關閉）：編輯**站台**，填「BBS 帳號」、勾「存密碼」並填密碼，再勾「自動登入」。BBS 帳號是登入頁上打的代號，不是 SSH 位址裡的 `bbsu`；它會寫進設定檔，密碼不會。
  - 開程式後第一次成功連上時，程式看到帳號和密碼的提示才送出，各帶一個 `Enter`，然後就停。「刪除其他重複登入的連線」和「請按任意鍵繼續」要自己按。
  - 每次開程式最多一次。一開始連不上、之後按「重新連線」才連上也算第一次；登入過再重新連線，或先改連別的**站台**，就不會自動登入。
  - 你先打字、貼上，或輸入法正在組字，程式就不再自動送。認不出提示時什麼都不送，這時「送出密碼」還在。
  - 密碼錯誤時，程式會關掉這個**站台**的自動登入，並在狀態列提示。設定檔存不進去時關不掉，狀態列會寫下次開程式還會自動登入。之後改任何設定時存進去了，就會一起關掉，狀態列的提示也跟著改。
- 無法讀取已存密碼時，狀態列、清單與表單都會提示，可重試、重新輸入，或取消勾選「存密碼」將其刪除。
- 修改**站台**位址後須重新輸入密碼；刪除**站台**時，對應的密碼也會一併刪除（原因見 [ADR-0005](docs/adr/0005-a-saved-password-belongs-to-an-address.md)）。

## 鍵盤、輸入法與剪貼簿

### 鍵盤與焦點

- **格子畫面**在開啟與按「重新連線」後都會自動取得焦點，無需先點擊畫面。未連線時輸入的字元會直接丟棄，不會暫存到連上後補送。
- 除了讀文章時用來捲**長頁**的鍵，以及圖片放大時（都見下方〈讀文章〉），以下按鍵會直接送給**站台**：可列印英數字與符號、方向鍵、`Enter`、`Esc`、`Backspace`、`Tab`、`Shift+Tab`、`PgUp`、`PgDn`、`Home`、`End`、`Ctrl+A`～`Z`。
- 除了一般字元外，送往**站台**的按鍵優先權高於程式與 `gpui-kit` 的快捷鍵（原因見 [ADR-0002](docs/adr/0002-site-keys-first-characters-at-key-down.md)）。`Ctrl+C`、`Ctrl+V`、`Ctrl+Q` 皆會送往**站台**，因此關閉程式請使用 `Alt+F4` 或視窗右上角的 `✕`。

### 讀文章

文章會接成**長頁**，最下面的狀態列固定不動：

| 操作 | 作用 |
| --- | --- |
| 空白鍵、`PgDn`、`→` | 往下捲一頁（留一行重疊） |
| `PgUp` | 往上捲一頁 |
| `↑`、`↓` | 捲一行 |
| 滾輪 | 平滑捲動，不會送任何鍵離開文章 |

- 在文章最底再按空白鍵、`PgDn`、`→`、`↓`，會照送**站台**；在最頂端按 `↑`、`PgUp` 沒有反應。
- 推完文會直接跳到文章最底，看到自己那則；取消的話留在剛才讀的地方。PTT 推完會回到文章列表，程式會自己再進同一篇，不畫列表。
- 其他鍵都照送。`End` 直接到文章最後，中間的頁往上捲時才抓。
- 圖片網址下面會直接開圖，左上角是縮放比例。按右上角的「放大」看大圖，按 `Esc` 或點一下關掉；放大時按的鍵都不送給**站台**。
- 會開的網址：`i.imgur.com` 的圖、`imgur.com` 的單張頁、`i.meee.com.tw` 的圖、有圖片副檔名的 `meee.com.tw`、`pbs.twimg.com/media/`、`i.urusai.cc` 和 `l.urusai.cc` 的圖。相簿、影片、推文頁和折成兩列的網址不開。
- 超過 20 MB 或 5000 萬像素的圖要點「圖太大，點我下載」才會抓；開不了的可以點一下重試。
- 選取範圍跨過圖時，只會複製到文字。
- 狀態列照 PTT 送來的畫，上面的頁數是 PTT 停在哪一頁，不是正在讀的地方；往回捲已經接好的頁時，兩邊可能差很多。

### 實況模式

在文章裡按狀態列的「實況」或 `Ctrl+Shift+L` 進入，再按一次離開，回到這篇文章的最底。不在文章裡、正在寫**推文**、組字或貼上時不能進入。

- **推文清單**從進入時文章最後一頁的**推文**開始，不顯示有些看板會附在時間前面的 IP；時間可以在設定頁打開。作者插的字、`※ 編輯:` 這類列照順序顯示，用淡色。還沒讀到最後一頁時，程式會送一次 `End`。
- 用滾輪、`↑`、`↓`、`PgUp`、`PgDn`、`Home`、`End` 捲，網址可以點。**實況模式**裡按的鍵都不直接送給**站台**：字進底部的輸入框，`Esc` 也不會離開。組字時這些鍵歸輸入法：`Enter` 確認組字、`Esc` 取消組字，都不會送出**推文**。
- **送出推文**：在輸入框打字，選推、噓或 →（預設推，選了就留著），按 `Enter` 就送，不再問一次。程式替你送 `←`、`X`、類別、內容和 `y`，再送 `→`、`End` 回來，自己那則接在**推文清單**最底。
  - 正在更新時按 `Enter`，等那次更新完才送；底部寫「送出中」。送完之前再按 `Enter` 沒有作用，字留在輸入框。暫停時也送得出去，送完還是暫停。
  - PTT 不給選類別（離上一則太近）時照 PTT 給的送成 →；看板不給噓時，選噓也送成 →。
  - 輸入框旁邊寫著還剩幾欄（全形字算 2 欄），滿了就打不進去，貼上太長的字只留放得下的部分。能打多長看 PTT 的輸入欄：推過一則之後就是準的，在那之前照**站台**設定的 BBS 帳號估，沒填就先當成最長的 ID。程式不會把一句話拆成兩則。
  - 有 Big5-UAO 沒有的字時先問要不要去掉，決定之前這則不會送出。
  - PTT 不收時，輸入框上面用紅字寫 PTT 說的原因，打的字放回輸入框，更新照常。程式會替你按一次 `Enter` 關掉 PTT 的訊息。
  - 還沒送出就離開**實況模式**或斷線，打的字留到下次進**實況模式**；連到別的**站台**或關掉程式就沒了。
  - PTT 要確認的內容跟打的不一樣就不答 `y`，離開**實況模式**，讓你看著 PTT 的問句自己決定。
  - 送到一半按「離開實況」，會先送完再離開，底部寫「送出中，送完就離開」；再按一次就馬上離開，停在 PTT 當時的**頁面**。
- **自動更新**：從上一次讀完算起，每 3 秒送一次 `←`、`→`、`End` 重讀文章，新的**推文**接在最底。一次多出超過一頁時送 `PgUp` 往回補（中間接不上時加送 `PgDn`），最多 10 頁；再多就寫「略過 N 列」，從最新那一頁接著加。文章改到接不回去時寫「文章有變動」。
- 停在最底時會跟著新的**推文**捲；往上捲之後正在看的不會動，底部寫「↓ N 則新推文」，按它或捲回最底就繼續跟。
- 底部的按鈕可以暫停和繼續，暫停時旁邊寫「已暫停」。連續 30 分鐘沒有新**推文**會自己暫停，按一下繼續；視窗縮到最小時也不送鍵（已經按 `Enter` 的**推文**會先送完），還原就馬上更新一次。
- 斷線、等 5 秒還讀不到最後一頁、PTT 換到認不出的**頁面**，或回到列表時游標不在這篇文章上，會自己離開，狀態列寫原因。自己離開時（斷線除外），接著打的字都不會送出，免得打到一半的**推文**變成 PTT 的指令；點一下**格子畫面**，或停下來 1 秒再按 `Esc`，才繼續操作 PTT。更新途中等 5 秒沒回應、但**頁面**還認得，就等下一次再接著讀，同一個鍵不重送。
- 離開就不再更新，回到文章最底。剛好在更新途中離開時，程式會把剩下的 `→`、`End` 送完才回得到最底，這段時間不畫列表。
- 視窗停在其他視窗上面，標題列換成文章標題。拖標題列移動、拖邊框改大小，最小 240×200。第一次是 360×600，之後用上次**實況模式**的大小和位置；那個位置不在任何螢幕上了，就放回最近的螢幕裡。
- 離開時視窗變回進入前的大小和位置（原本是最大化就再最大化），不再置頂。
- 還不能選取**推文清單**裡的文字。

### 中文輸入法

- 使用 Windows 系統輸入法輸入中文。組字中的文字會以藍底白字顯示於游標處，確認後才轉成該**站台**的編碼送出。
- Big5-UAO **站台**上，Big5-UAO 無法表示的字元（如 emoji）不會送出，同段其他字元照常送出，狀態列會列出被略過的字，按下一個鍵後提示即消失。
- 未連線時確認的字不會送出；按「重新連線」、離開**實況模式**、從**格子畫面**開啟對話框或點到其他輸入框時，組到一半的字會直接捨棄。
- **格子畫面**取得焦點時輸入法預設為開啟狀態，使用微軟注音輸入帳號、密碼或單鍵指令前，請先按 `Shift` 切回英文。組字期間方向鍵、`Enter`、`Esc` 由輸入法處理，非組字期間則送往**站台**（讀文章時方向鍵用來捲**長頁**）（已由真人以微軟注音驗證，未驗證項目見 [`docs/validation-report/02-input-and-interaction.md`](docs/validation-report/02-input-and-interaction.md#v-03-中文輸入法能用嗎) 的 V-03）。

### 選取、複製與貼上

- **網址**：所有**頁面**上 `http://`、`https://` 開頭的網址都有底線，點一下用預設瀏覽器開；在網址上拖曳照樣是選字。**長頁**和**推文清單**裡折成好幾列的網址會接成一個；其他地方被折斷的不能點，免得開錯。
- **選取與複製**：以滑鼠在**格子畫面**拖曳即可選取文字（選到全形字任一半即選取整字），按 `Ctrl+Shift+C` 或 `Ctrl+Insert` 複製；多行之間保留換行並去除行尾空白。點擊畫面或選取區內容被新**頁面**覆寫時選取即取消。選取和複製不會送出任何資料給**站台**；讀文章時用滾輪捲，程式會在需要時跟 PTT 要下一頁。
- **貼上**：按 `Ctrl+Shift+V` 或 `Shift+Insert` 貼上。換行會轉為 `Enter`，`Tab` 轉為 4 個空白，並移除 `ESC` 等控制字元。
  - 長文會分段節流送出（每秒約五、六百個中文字），狀態列顯示「貼上中」，期間打字會排隊等待貼完再送；按「停止貼上」、重新連線或斷線時，剩餘內容會立即丟棄，不會流入新連線（原因見 [ADR-0003](docs/adr/0003-a-paste-belongs-to-its-connection.md)）。
  - Big5-UAO **站台**上，若內容含 Big5-UAO 缺少的字元，會先彈窗列出缺字並詢問是否移除後再貼，確認前不會送出任何內容。
  - 在文章編輯器以外的**頁面**貼上多行文字，效果等同連續按下多次 `Enter`，請留意操作位置。

### 保留鍵清單

以下按鍵**不會**送給**站台**（讀文章時用來捲**長頁**的鍵另見〈讀文章〉）：

| 鍵 | 給誰用 |
| --- | --- |
| `Alt+F4`、`Alt+空白鍵`、`Alt+Tab`、`Win` 鍵組合、`Ctrl+Esc`、`Ctrl+Shift+Esc` | Windows |
| `Shift+F10` | `gpui-kit` 的右鍵選單 |
| `Ctrl+Shift+V`、`Shift+Insert` | 貼上 |
| `Ctrl+Shift+C`、`Ctrl+Insert` | 複製選取的文字 |
| 其他 `Alt` 組合（包括 `Ctrl+Alt`，但打得出字的 `AltGr` 會送）、其他 `F1`～`F12`（單獨按，或加 `Shift`、`Ctrl`）、`Insert`、`Delete`、`Shift+Delete` | 還沒有人用 |
| `Ctrl+Shift+L` | 進出**實況模式** |
| `Ctrl+Shift` 加其他鍵 | 還沒有人用（除錯版的 `Ctrl+Shift+I` 是 `gpui-kit` 的檢查器） |
| `Ctrl+數字`、`Ctrl+符號` | 還沒有人用（縮放跟著視窗大小走，不需要快捷鍵） |
| `Ctrl+空白鍵`、`Ctrl+Enter`、`Ctrl+Backspace`、`Ctrl+Tab`、`Ctrl+Delete`、`Ctrl+方向鍵`、`Ctrl+Home`、`Ctrl+End`、`Ctrl+PgUp`、`Ctrl+PgDn` | 還沒有人用（`Ctrl+空白鍵` 不要拿來用，有些輸入法用它開關） |
| `Shift+方向鍵`、`Shift+Home`、`Shift+End`、`Shift+PgUp`、`Shift+PgDn` | 還沒有人用 |

> 新增快捷鍵時，請從「還沒有人用」的鍵位中挑選，使用 `cx.bind_keys` 綁定，並同步更新上表。按鍵位元組對應定義於 [`crates/bbs-app/src/keys.rs`](crates/bbs-app/src/keys.rs)，測試位於 [`crates/bbs-app/tests/session/keyboard.rs`](crates/bbs-app/tests/session/keyboard.rs) 與 [`crates/bbs-app/tests/keyboard_on_windows/`](crates/bbs-app/tests/keyboard_on_windows/)（`Alt+F4`、`Alt+空白鍵` 與真實 `Alt+Tab` 需人工驗證）。

## 專案架構與開發

Workspace 由四個 crate 組成，核心層（`bbs-screen`、`bbs-codec`、`bbs-net`）皆不依賴 GPUI：

| Crate | 職責 |
| --- | --- |
| [`crates/bbs-screen`](crates/bbs-screen) | 80×24 **畫面模型**與格線資料結構 |
| [`crates/bbs-codec`](crates/bbs-codec) | 手寫 Big5-UAO、UTF-8 與 ANSI 控制碼解碼／編碼器（見 [ADR-0001](docs/adr/0001-single-hand-written-parser-big5-first.md)） |
| [`crates/bbs-net`](crates/bbs-net) | WebSocket / Telnet 與 SSH 連線管理、錄製與重播工具（`ptt-record`、`ptt-replay`） |
| [`crates/bbs-app`](crates/bbs-app) | GPUI 視窗、自訂格子繪製元件、輸入法、設定頁、站台管理與背景截圖／效能工具 |

### 開發檢查與測試

推送前請執行完整檢查腳本（與 CI `check` job 相同，包含格式、clippy、依賴邊界與測試）：

```bash
scripts/check.sh
```

單獨執行測試：

```bash
cargo test --locked --workspace
cargo test-screenshots
```

第二行執行 `bbs-app` 需要 `screenshot` feature 的測試（例如 `session`、設定頁、密碼與截圖）；第一行會略過這些測試，而且不會提示。

### 架構決策紀錄（ADR）

- [0001 - 只寫一套自己的解析器，Big5-UAO 優先，不用 vte](docs/adr/0001-single-hand-written-parser-big5-first.md)
- [0002 - 站台的鍵排在快捷鍵前面，字在按下時就送](docs/adr/0002-site-keys-first-characters-at-key-down.md)
- [0003 - 貼上屬於一條連線，一段一段送，其他要送的排在後面](docs/adr/0003-a-paste-belongs-to-its-connection.md)
- [0004 - 換字型不換格子：格子一直照內附字型量](docs/adr/0004-chosen-fonts-are-drawn-in-the-bundled-grid.md)
- [0005 - 存的密碼跟著位址，按了才送，每次連線只送一次，而且不帶 Enter](docs/adr/0005-a-saved-password-belongs-to-an-address.md)
- [0006 - SSH 記住第一次看到的主機金鑰，沒有地方記就不連](docs/adr/0006-ssh-trusts-the-first-host-key-and-nothing-without-a-file.md)
- [0007 - 每種開法只開一個視窗，用 Win32 的 mutex 和管道](docs/adr/0007-one-window-per-launch-mode-through-a-win32-mutex-and-pipe.md)
- [0008 - UTF-8 裡寬度模糊的字一律佔 2 格](docs/adr/0008-ambiguous-width-characters-take-two-cells.md)
- [0009 - 改設定前先重讀設定檔，不加鎖](docs/adr/0009-a-change-starts-from-the-settings-file-as-it-is-now.md)
- [0010 - 開不起來或出錯時跳訊息框，只給桌面前的人看](docs/adr/0010-a-failure-is-told-in-a-message-box-to-a-person-only.md)
- [0011 - 文章接成一長頁，程式只在捲動、推文後和實況模式自己送鍵](docs/adr/0011-an-article-is-read-as-one-long-page.md)
- [0012 - 只從名單上的圖床開圖，圖只放在記憶體](docs/adr/0012-pictures-come-only-from-listed-hosts-and-stay-in-memory.md)
- [0013 - 實況模式開著時，程式照時間自己送鍵](docs/adr/0013-live-mode-sends-keys-on-a-timer.md)
- [0014 - 實況模式把原本的視窗設成最上層，不另開一個](docs/adr/0014-live-mode-floats-the-same-window.md)

## 紀錄檔、字型與授權

- **錯誤紀錄**：位於 `%LOCALAPPDATA%\ptt-gpui\bbs-app.log`，不含密碼、輸入文字與**頁面**內容；程式 panic 時僅記錄發生位置，不記錄訊息內容。
- **開不起來或出錯時**：視窗開不起來、或程式 panic 時會跳一個訊息框，寫明記錄檔的位置（見 [ADR-0010](docs/adr/0010-a-failure-is-told-in-a-message-box-to-a-person-only.md)）。
- **內附字型**：[更紗等寬黑體 TC](https://github.com/be5invis/Sarasa-Gothic) v1.0.44（SIL OFL 1.1），置於 [`crates/bbs-app/assets/fonts/sarasa-mono-tc/`](crates/bbs-app/assets/fonts/sarasa-mono-tc/)，編譯時打包進執行檔。
- **專案授權**：本專案採 [MIT](LICENSE-MIT) 或 [Apache-2.0](LICENSE-APACHE) 雙授權。
