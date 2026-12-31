# 發版

推一個 `v*` tag，GitHub Actions 的 [`release.yml`](../.github/workflows/release.yml) 就會編出**發布版**、打包，建成 GitHub Release 的草稿。人補好說明、在 Windows 上開過一次，再按 Publish。按下去之前，使用者的程式查不到這一版（[ADR 0017](adr/0017-the-program-replaces-its-own-exe-when-it-ends.md)）。

## 步驟

1. **改版本號**：開 PR 改 `Cargo.toml` 的 `[workspace.package]` 的 `version`，跑一次 `cargo check` 讓 `Cargo.lock` 跟著改，合併進 `main`。

2. **推 tag**：在 Mac 的終端機整段貼上。版本號從 `main` 的 `Cargo.toml` 讀，tag 打在 `main` 最新的 commit。

   ```bash
   cd ~/dev/FlowPTT
   git fetch origin
   tag="v$(git show origin/main:Cargo.toml | sed -n 's/^version = "\(.*\)"$/\1/p')"
   git tag "$tag" origin/main
   git push origin "$tag"
   ```

   成功時最後一行有 `[new tag]`。接著到 [Release 的執行結果](https://github.com/crytropy/FlowPTT/actions/workflows/release.yml)等兩個 job 都變綠。

3. **補說明**：到 [Releases](https://github.com/crytropy/FlowPTT/releases) 找標著 Draft 的那一版，按鉛筆圖示寫說明，按 Save draft。zip 的 SHA-256 在那次執行結果的 Summary 頁。

4. **在 Windows 11 上開一次**：用瀏覽器從草稿下載 zip（要登入 GitHub），解壓後點兩下 `flowptt.exe`。成功的樣子：
   - 視窗打得開，連得上**站台**。
   - 「設定 → 程式更新」的版本是這一版，而且沒有寫「開發版本，不會自己更新」。

   發出去的新版如果一開就當，程式不會自己退回舊版，所以這一步不能跳過。

5. **按 Publish**：回到草稿按鉛筆圖示，不要勾 Set as a pre-release，勾著 Set as the latest release，按 Publish release。

## zip 裡有什麼

`FlowPTT-v<版本>-windows-x64.zip` 最上層是一個同名的資料夾，裡面有 `flowptt.exe`、`LICENSE-MIT`、`LICENSE-APACHE`、`THIRD-PARTY-LICENSES.txt`（[產生方式](third-party-licenses.md)）。**程式更新**照這個檔名和結構找新版，所以不能改。zip 也不能超過 100 MB，解開的 `flowptt.exe` 不能超過 256 MB，超過的話已經發出去的版本不會換（[ADR 0017](adr/0017-the-program-replaces-its-own-exe-when-it-ends.md)）。

## 試跑，不建 Release

手動觸發只會編和打包，把 zip 存成 artifact，不會建 Release：

```bash
gh workflow run release.yml --repo crytropy/FlowPTT --ref <分支>
```

跑完用 `gh run download <run-id> --repo crytropy/FlowPTT -n flowptt-release` 下載。建草稿的 job 只有推 tag 才會跑，試跑時顯示為 skipped。

## 失敗的時候

- **`The tag is …, but Cargo.toml says the version is …`** 或 **`… is not on origin/main`**：tag 打錯了，沒有編也沒有建 Release。用 `git push origin --delete <tag>` 和 `git tag -d <tag>` 刪掉 tag，改好再推一次。
- **其他步驟失敗**：在執行結果按 Re-run failed jobs。草稿已經建出來又要整個重跑的話，先刪掉舊草稿，不然會有兩份。
- **按 Publish 之前發現程式有問題**：刪掉草稿和 tag，修好合併進 `main` 之後再推一次同一個 tag。
