# 第三方授權

發布 `flowptt.exe` 時要附 `THIRD-PARTY-LICENSES.txt`。這個檔不進 repo，每次發版在 repo 的根目錄重新產生：

```bash
bash scripts/third-party-licenses.sh
```

- macOS 在終端機跑，Windows 在 Git Bash 跑（GitHub Actions 用 `shell: bash`）。
- 成功時最後一行是 `Saved target/THIRD-PARTY-LICENSES.txt`，檔案在 repo 的 `target` 裡。失敗時不會留下舊的檔案。
- 不用先裝東西。指令第一次會把 [`cargo-about`](https://github.com/EmbarkStudios/cargo-about) 裝進 `target/cargo-about`，要連 crates.io。版本釘在 `scripts/third-party-licenses.sh` 的 `cargo_about_version`；要升級就改那一行。

## 檔案裡有什麼

1. 套件清單，一行一個：名稱、版本、授權、crates.io 網址。
2. 這些套件的授權全文，每份前面列出用它的套件。
3. 內嵌的更紗等寬黑體 TC（SIL OFL 1.1）和 `pyUAO` 對照表（MIT）的授權全文，取自跟它們放在一起的 `LICENSE`。

套件只算編 Windows 版 `flowptt.exe` 用到的：

- 編進執行檔的，照 `cargo tree -e normal,no-proc-macro`。
- 程序巨集（proc macro）也算，因為它產生的程式碼會編進執行檔；巨集自己依賴的套件（例如 `syn`）只在編譯時跑，不算。
- 只在測試、build script 或其他平台用到的不算。

`cargo-about` 分不出巨集依賴的套件，所以指令照 `cargo tree` 把它們濾掉。這些套件的授權還是要在允許清單裡。

## 失敗的時候

- **`cargo-about found a licence that about.toml does not accept`**：上面幾行的 `failed to satisfy license requirements` 指出是哪個套件。先讀那個授權，確定可以跟著 `flowptt.exe` 一起發布，再加進 [`about.toml`](../about.toml) 的 `accepted`。只想讓一個套件用，就像 `[option-ext]` 那樣寫在它自己名下。
- **`A licence file named in about.toml changed`**：`about.toml` 裡有 `clarify` 的套件，授權檔 `cargo-about` 自己認不出來，所以寫明是哪個檔、是什麼授權、SHA-256 是多少。升級套件後檔案變了就會停在這裡。讀過新的檔案，確定授權沒變，再把 `checksum` 改成錯誤訊息裡那個套件的新檔案的 SHA-256（`shasum -a 256 <檔案>`；檔案在 `~/.cargo/registry/src/` 底下）。
- **`cargo-about left out crates that are in flowptt.exe`**：`cargo-about` 漏了 `cargo tree` 看得到的套件，通常是 `about.toml` 的 `targets` 或 `flowptt` 的功能跟編譯時不一樣。

`warning: config found for a crate not present in the graph` 不會失敗，表示 `about.toml` 裡那個套件已經不用了，可以刪掉那一段。

授權檔認不出來、`about.toml` 也沒寫的套件，會放標準的授權文字，並註明 `No licence text was recognised in these packages`。升級套件後這一段多出新名字，就去看它是不是真的沒附授權檔；有附就加一段 `clarify`。
