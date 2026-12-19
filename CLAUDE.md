# pxcheck 工作規則

規劃、結構、比對流程、介面規格與各階段的結果都在 [docs/PLAN.md](docs/PLAN.md)，開始工作前先讀。

## 語言

- 用繁體中文回覆，包括進度回報；不刻意修辭。
- 程式碼註解用繁體中文。
- commit 訊息沿用目前的慣例：英文，第一行是摘要，內文分 Core／CLI／App 說明。

## 程式結構

- 不要把邏輯集中在單一檔案。演算法放在 `crates/core`（不依賴 GUI、不產生介面文字）；app 分成 `model`（狀態與背景工作）、`commands`（對話框等操作流程）、`views`（只負責繪製）。
- `main.rs` 只做初始化。新功能依職責放進對應模組，檔案變大時再拆。

## 多語系

- 介面先支援繁體中文（zh-TW），但要保留多語系的空間：所有介面文字放在 `crates/app/locales/app.yml`（CLI 為 `crates/cli/locales/cli.yml`），程式用 `t!("key")` 取用，不寫死在程式碼中。
- 錯誤在 model 中以型別保存，顯示時才翻譯。
- 不依作業系統語言決定介面語言（開發用的 Windows 系統語言是日文，使用者讀繁體中文）。
- 字型維持系統預設（`.SystemUIFont`），不依語系或平台強制指定。日文 Windows 上 `\` 顯示為 `¥` 是正常的。

## Git

- 只在使用者要求時提交。

## 檢查

提交前：

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets   # 不能有警告
cargo test --workspace
cargo test -p pxcheck-core -- --ignored recycle_bin   # 會把暫存檔移到資源回收筒再還原
```

介面的變更要實際啟動程式操作並截圖確認，不只看測試結果。完成一個階段後更新 PLAN.md 的結構樹與「Mx 結果」。
