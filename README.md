# pxcheck

找出資料夾中重複或相似圖片的桌面應用程式，使用 Rust + [GPUI](https://gpui.rs) 開發。

## 功能（規劃中）

- 選擇資料夾後掃描其中的圖片（可包含子資料夾）
- 找出內容完全相同的檔案（檔案雜湊）
- 找出視覺上相似的圖片（感知雜湊 pHash），可調整相似度門檻
- 依群組顯示疑似重複的圖片，每張圖提供「保留／刪除」等按鈕讓使用者選擇
- 刪除時移到資源回收筒，不直接永久刪除

## 平台

先以 Windows 為主要開發平台，之後支援 macOS 與 Linux。

## 建置與執行

需要 Rust 1.96 以上。Windows 上需要 MSVC 工具鏈（Visual Studio Build Tools）與 Windows SDK。

```sh
cargo run -p pxcheck            # GUI
cargo run -p pxcheck-cli -- <資料夾>   # 命令列，驗證比對核心用
cargo test --workspace
```

| Crate | 路徑 | 說明 |
|---|---|---|
| `pxcheck-core` | `crates/core` | 掃描、雜湊、分組，不依賴 GUI |
| `pxcheck-cli` | `crates/cli` | 命令列工具 |
| `pxcheck` | `crates/app` | GPUI 主程式 |

## 開發

詳細規劃見 [docs/PLAN.md](docs/PLAN.md)。
