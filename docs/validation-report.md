# GPUI 驗證報告

> 驗證目標：以 Windows 11 正式 PTT BBS 客戶端實作，評估 **GPUI 0.3.0** 與 **gpui-kit 1.0.0** 開發桌面工具與由 AI Agent 實作的可行性。

| 項目 | 說明 |
| --- | --- |
| 驗證環境 | Windows 11 Pro 10.0.26300、`rustc 1.100.1`（由 `rust-toolchain.toml` 鎖定） |
| 驗證版本 | `gpui` 0.3.0、`gpui-kit` 1.0.0 |
| 結論分級 | **可以**、**可以但要繞路**、**不行**；尚未驗證者標示為「未驗」 |
| 證據檔案 | 截圖與量測紀錄置於 `docs/validation/` |

---

## 總結

> **結論**：GPUI 0.3.0 加 gpui-kit 1.0.0 做得出這個 PTT 客戶端。真人在實體 Windows 11 上連正式**站台**，走完登入 → 進看板 → 讀文章 → 推文 → 在 Test 板發文 → 登出（見「[附錄：手動測試清單（#24）](validation-report/07-manual-checks-and-scope.md#附錄手動測試清單24)」）。**11 題沒有一題「不行」**（7 題「可以」、4 題「可以但要繞路」）。

要繞路的地方，都是 GPUI 或 gpui-kit 沒做的功能：Windows 上沒有離屏算圖、周邊介面缺元件、沒有單一執行個體、一般的視窗不能置頂。[V-10](validation-report/05-dev-and-ai-experience.md#v-10-開發體驗如何) 的「[API 問題清單](validation-report/06-api-issues.md)」列了 33 個：28 個繞了，很多要讀 GPUI 的原始碼才知道怎麼繞；5 個沒繞，接受現況，其中 1 個 app 改不到（字貼圖取樣讓顏色差 1～2），4 個未處理（輸入法的游標位置、輸入法只能全開或全關、沒有焦點時約 30 FPS、新字第一次畫比較慢）。2026-12-19 查過上游：4 個上游已經修好但還沒發版，6 個有人回報還沒修（第 33 件是 2026-12-31 查的，另外算）；第 15 件原本的說法是錯的，在 Windows 上實測後改寫了，見「[查上游發現的事](validation-report/06-api-issues.md#查上游發現的事)」。

### 關鍵數字一覽

| 面向 | 數字 | 來源 |
| --- | --- | --- |
| 驗證題目 | 11 題全數通過（7 題**可以**、4 題**可以但要繞路**、0 題**不行**） | 下表 |
| API 問題清單 | 共 33 個（28 個**繞了**、1 個**app 改不到**、4 個**未處理**） | [06 API 問題清單](validation-report/06-api-issues.md) |
| Agent 寫 GPUI 錯誤率 | CI 紅燈 2／9 PR（約 22%）；含本機修錯 commit 與 review 共 6／9（含爭議 7／9） | [V-10](validation-report/05-dev-and-ai-experience.md#v-10-開發體驗如何) |
| 資源用量（實體 Windows 11） | 連正式**站台**啟動 403～908 ms（2026-12-29，`5c86d69`，兩批共 6 次）；`--fake-page`、螢幕縮放 200%，九版輪流量，各 18 次，拿掉偶爾特別慢的以後中位數 `7efb361` 400.5 ms、`5c86d69` 447 ms，多的在程式開始跑之前（2026-12-29）；`5c86d69` 18 次裡有 7 次特別慢，753～809 ms；連線閒置 30 秒後 working set 約 105 MB、private 約 108 MB（2026-12-29，`5c86d69`），2026-12-18 的 `7efb361` 約 103 MB、108 MB | [V-11](validation-report/04-runtime-and-performance.md#v-11-資源用量多少) |

### 11 題驗證結果

| 題目 | 結論 | 依據 |
| --- | --- | --- |
| [V-01](validation-report/01-rendering-and-testing.md#v-01-能不能不搶焦點地測試和截圖) 不搶焦點地測試和截圖 | **可以但要繞路** | CI 的 Windows runner；真人沒在自己的桌面上試過 |
| [V-02](validation-report/01-rendering-and-testing.md#v-02-中文字型和格子對得齊嗎) 中文字型和格子對齊 | **可以** | CI 的 Windows runner 截圖；真人在實體 Windows 看過行高和 ANSI 圖 |
| [V-03](validation-report/02-input-and-interaction.md#v-03-中文輸入法能用嗎) 中文輸入法 | **可以** | 真人在 Windows 11 用微軟注音；**格子畫面**的選字視窗往上開、往下開都不蓋字（微軟注音、善解輸入法，#109）。**實況模式**的輸入框在 FS024 用真的微軟注音自動測過，也不蓋字（#146）；真人用注音試過，也沒蓋到。0c輸入法、善解輸入法各只試過一件事，其他輸入法沒試 |
| [V-04](validation-report/04-runtime-and-performance.md#v-04-自訂-element-的效能和彈性夠嗎) 自訂 Element 的效能 | **可以** | 實體電腦（很快的那台）；處理器慢、用 Intel UHD Graphics 的 FS024 在螢幕外量過，捲有很多圖的**長頁**也有 60 FPS |
| [V-05](validation-report/04-runtime-and-performance.md#v-05-tokio-和-gpui-能共存嗎) tokio 和 GPUI 共存 | **可以** | CI 的 Windows runner 對假伺服器，加上真人連正式**站台**；重連、睡眠、拔網路線沒試 |
| [V-06](validation-report/03-windows-shell-and-ui.md#v-06-自繪標題列正常嗎) 自繪標題列 | **可以** | Parallels 虛擬機的自動測試，加上真人在實體 Windows |
| [V-07](validation-report/05-dev-and-ai-experience.md#v-07-能只靠-cratesio-裝起來嗎) 只靠 crates.io 安裝 | **可以** | `Cargo.lock`，CI 每次檢查 |
| [V-08](validation-report/03-windows-shell-and-ui.md#v-08-gpui-kit-夠做本專案的周邊介面嗎) gpui-kit 夠不夠做周邊介面 | **可以但要繞路** | Windows 11 虛擬機；真人用正式版改過設定、用存的密碼登入 |
| [V-09](validation-report/03-windows-shell-and-ui.md#v-09-單一執行個體做得到嗎) 單一執行個體 | **可以但要繞路** | Parallels 虛擬機的自動測試，加上真人在實體 Windows |
| [V-10](validation-report/05-dev-and-ai-experience.md#v-10-開發體驗如何) 開發體驗 | **可以但要繞路** | Mac 容器裡量編譯時間；增量編譯比門檻多約 1 秒 |
| [V-11](validation-report/04-runtime-and-performance.md#v-11-資源用量多少) 資源用量 | **可以** | 真人在實體 Windows 用正式版連正式**站台**；`5c86d69` 啟動都在 1 秒內，九版 171 次裡有一次 2759 ms（`b71ea31`）；有幾版的執行檔在程式開始跑之前會被多等，不是程式自己的程式碼變慢（#110）；查到是 F-Secure 的掃描服務，每次建會被等的那幾版時都要先算一陣子：使用者的電腦上約 0.14 秒，FS024（處理器慢）上約 0.4 秒；使用者決定暫不處理（#113） |

### 尚未驗證的範圍

- **作業系統與硬體**：Windows 10、慢的電腦。
- **輸入法與無障礙**：微軟注音以外的輸入法、螢幕報讀器（見「[附錄：無障礙（#23）](validation-report/07-manual-checks-and-scope.md#附錄無障礙23)」）。
- **版本升級成本**：GPUI 改版時要改多少程式（驗證期間沒有新版可以升）。

---

## 章節

| 章節 | 包含 | 重點 |
| --- | --- | --- |
| [01 畫面和測試](validation-report/01-rendering-and-testing.md) | V-01、V-02 | 背景截圖怎麼繞過沒有離屏算圖；字型、行高、縮放的截圖 |
| [02 輸入和操作](validation-report/02-input-and-interaction.md) | V-03、附錄：鍵盤、選取與複製、貼上 | 微軟注音；按鍵延遲；貼上的限速 |
| [03 Windows 視窗和周邊介面](validation-report/03-windows-shell-and-ui.md) | V-06、V-08、V-09 | 自繪標題列；gpui-kit 對話框和設定頁；單一執行個體 |
| [04 效能和執行](validation-report/04-runtime-and-performance.md) | V-04、V-05、V-11、附錄：SSH 加 UTF-8 | 幀率、記憶體、CPU 的數字 |
| [05 開發體驗](validation-report/05-dev-and-ai-experience.md) | V-07、V-10 | 編譯時間；**agent 寫 GPUI 的錯誤率** |
| [06 API 問題清單](validation-report/06-api-issues.md) | V-10 | **GPUI 和 gpui-kit 的 33 個問題**，分 5 組 |
| [07 真人測試和範圍](validation-report/07-manual-checks-and-scope.md) | 附錄：無障礙、Windows 10、第一次連正式**站台**、手動測試清單、**實況模式**、從 GitHub 做**程式更新** | 真人在實體 Windows 上走過的流程；還沒驗的範圍 |
