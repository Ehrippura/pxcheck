# pxcheck 開發規劃

## 1. 技術選型

| 用途 | Crate | 說明 |
|---|---|---|
| GUI 框架 | `gpui` 0.3.0 + `gpui_platform` 0.3.0 | Windows 用 DirectX 11，macOS 用 Metal，Linux 用 wgpu。尚未 1.0，版本用 `=0.3.0` 釘住 |
| UI 元件 | `gpui-kit` 1.0.0（原 gpui-component） | 內含 gpui、平台後端、元件與預設資源，本身釘 `gpui =0.3.0`。提供 Button、Checkbox、Slider、Progress、Dialog、VirtualList 等 |
| 選資料夾 | gpui 內建 `cx.prompt_for_paths` | 不需要 `rfd` |
| 讀取圖片 | `image` 0.25 | jpg/png/gif/webp/bmp/tiff；HEIC、RAW 暫不支援 |
| 感知雜湊 | `image_hasher` 4.0（需 Rust 1.96 以上） | 預設的 pHash（DCT）。演算法以 trait 抽象，可替換，見第 3 節 |
| 完全相同 | `blake3` | 讀檔時順便對內容算雜湊 |
| 走訪目錄／平行化 | `walkdir`、`rayon` | |
| 移到資源回收筒 | `trash` 5.4 | crates.io 標示為 Unmaintained，包在 trait 後面，必要時改用 Windows `IFileOperation` |

## 2. 專案結構

```
pxcheck/
├─ Cargo.toml                 # workspace
├─ crates/core/               # 比對核心，不依賴 GUI，不產生介面文字
│  ├─ src/
│  │  ├─ analyze.rs           # 整體流程：掃描 → 讀檔、解碼、雜湊 → 分組；進度、取消
│  │  ├─ scan.rs              # 走訪資料夾
│  │  ├─ decode.rs            # 解碼（含 EXIF 轉正）
│  │  ├─ content_hash.rs      # blake3，判斷逐位元組相同
│  │  ├─ perceptual/          # 感知雜湊，可替換
│  │  │  ├─ mod.rs            # PerceptualHasher trait、PerceptualHash、內建清單與預設
│  │  │  ├─ phash.rs          # pHash（預設），唯一使用 image_hasher 的檔案
│  │  │  └─ dhash.rs          # dHash，只用 image 自行實作
│  │  ├─ group.rs             # Union-Find 分組、建議保留
│  │  ├─ record.rs            # 單張圖片的分析結果
│  │  ├─ error.rs             # 錯誤型別（由呼叫端翻譯）
│  │  └─ formats.rs           # 支援的副檔名
│  ├─ tests/similarity.rs     # 合成圖片的整合測試與門檻校正
│  └─ examples/make_samples.rs # 產生手動測試用的範例圖片
├─ crates/cli/                # 驗證演算法用的命令列工具
│  ├─ locales/cli.yml
│  └─ src/ main.rs  args.rs（參數）  report.rs（輸出文字）  progress.rs（進度行）
└─ crates/app/                # GPUI 主程式
   ├─ locales/app.yml         # 介面文字（目前只有 zh-TW）
   └─ src/
      ├─ main.rs              # 進入點，只負責初始化
      ├─ i18n.rs              # 語系設定
      ├─ window.rs            # 視窗建立與生命週期
      ├─ commands.rs          # 使用者操作流程（對話框 → 模型）
      ├─ model/               # 狀態 Entity 與背景工作，不產生介面文字
      │  └─ folder_scan.rs
      └─ views/               # 畫面
         ├─ main_view.rs      # 根畫面，組合各元件
         ├─ toolbar.rs        # 之後加入 group_list / group_detail / confirm_dialog 等
         └─ status_panel.rs
```

### 開發原則

- **分層，不集中邏輯**
  - 演算法放在 `core`，不依賴 GUI。
  - app 內分成：
    - `model`：狀態與背景工作
    - `commands`：串接系統對話框等的操作流程
    - `views`：只負責繪製
  - `main.rs` 只做初始化。
  - 新功能依職責放進對應模組，單一檔案變大時再拆。
- **多語系**
  - 介面以繁體中文為主，但所有介面文字都放在 `locales/app.yml`，程式用 `t!("key")` 取用，不寫死在程式碼裡。
  - 錯誤在 model 中以型別保存，由 view 在顯示時翻譯。
  - 常見的 I/O 錯誤使用自己的翻譯，不直接顯示作業系統的訊息，因為它會跟著系統語言。
  - 語系由 rust-i18n 全域保存，gpui-component 內建元件的文字也會一起切換。
  - 不依作業系統語言自動選擇介面語言，之後在設定中讓使用者選。
  - 新增語系的步驟：
    1. 在 `app.yml` 每個 key 下加上翻譯。
    2. 把語系加入 `i18n::SUPPORTED_LOCALES`。
  - 語系檔在編譯時讀入。app 與 cli 的 `build.rs` 讓 cargo 在語系檔變更時重新編譯，否則只改語系檔時程式會繼續顯示舊文字。
  - CLI 也一樣，文字放在 `crates/cli/locales/cli.yml`。
- **字型維持系統預設**（`.SystemUIFont`），不依語系強制指定，讓作業系統決定各語言的顯示方式。

## 3. 比對流程

1. **掃描**：走訪資料夾（可選是否含子資料夾），依副檔名過濾，記錄路徑、大小、修改時間。
2. **讀檔與雜湊**：rayon 平行處理每張圖，每個檔案只讀一次：
   - 對內容算 blake3，相同的標為「完全相同」。blake3 每秒可處理數 GB，相對於解碼可忽略，所以全部都算，不先依檔案大小篩選。
   - 解碼 → 依 EXIF 方向轉正 → 算感知雜湊。預設的 pHash 是 64 位元：灰階、縮成 16×16、DCT、取 8×8 低頻、與中位數比較。
   - 無法解碼的檔案仍保留內容雜湊，可以和完全相同的檔案同組，並列為處理失敗。
   - M2 會在這一步同時產生約 256px 的縮圖給 UI 使用。
3. **相似**：感知雜湊的 Hamming 距離小於等於門檻視為相似。
4. **分組**：兩兩比對 Hamming 距離，小於等於門檻者用 Union-Find 合併成群組。1 萬張約 5×10⁷ 次比對，一秒內可完成；超過約 5 萬張改用 BK-tree。Union-Find 會連鎖合併（A~B、B~C 但 A≁C），因此群組內顯示每張與建議保留者的距離。
5. **門檻**：每個演算法有自己的預設門檻（pHash 為 64 位元中差 10 位元以內，依 M1 測試校正），UI 以滑桿提供嚴格／一般／寬鬆；相似度顯示為 `1 - 距離 / 位元數`。
6. **建議保留**：解析度最高 > 檔案最大 > 修改時間最早 > 路徑最短。

### 替換感知雜湊演算法

演算法以 `perceptual::PerceptualHasher` trait 抽象，`analyze` 以參數接收：

```rust
pub trait PerceptualHasher: Send + Sync {
    fn id(&self) -> &'static str;          // 識別碼，CLI 的 --hasher 與之後的快取使用
    fn bits(&self) -> u32;                 // 雜湊位元數 = 距離上限
    fn default_threshold(&self) -> u32;    // 依校正結果設定
    fn hash(&self, image: &DynamicImage) -> PerceptualHash;  // 圖已轉正
}
```

- 雜湊型別 `PerceptualHash` 不限 64 位元，可用 `from_u64`、`from_bytes`、`from_bits` 建立。多數雜湊套件輸出位元組，可直接用 `from_bytes`。
- 外部套件只在實作該演算法的檔案中使用（例如 `image_hasher` 只出現在 `perceptual/phash.rs`），分組、CLI、app 都不知道用的是哪個套件。
- 不同演算法的雜湊長度不同時距離視為最大值，不會誤判為相似；M4 的雜湊快取也需要以 `id()` 區分。

步驟：
1. 在 `perceptual/` 新增檔案並實作 trait。
2. 加入 `perceptual::builtin()`，CLI 即可用 `--hasher <id>` 選擇。
3. 執行 `cargo test -p pxcheck-core --test similarity -- --nocapture`：分組與門檻測試會對每個內建演算法各跑一次，並印出各變形與原圖的距離，依此設定 `default_threshold`。
4. 用實際照片以 CLI 比較（合成圖片無法涵蓋所有情況，見下面 dHash 的結果）。
5. 要改成預設時，修改 `perceptual::default_hasher()`。

已知限制：
- pHash 對 90° 旋轉（未標記 EXIF 方向的）、鏡像、大幅裁切的辨識力弱，v1 不處理，之後可加入對旋轉／翻轉版本一併算雜湊。
- pHash 只看亮度結構、不看顏色：同構圖換配色的圖會被判為相似（見 M1 結果）。之後可加入顏色特徵（例如平均色或色彩直方圖）來區分。

## 4. 介面

```
┌──────────────────────────────────────────────────────────────┐
│ [選擇資料夾] F:\Photos   ☑ 含子資料夾  相似度 ──●── [開始掃描] │
│ ████████████░░░░ 3,210 / 5,000   找到 42 組                     │
├──────────────┬───────────────────────────────────────────────┤
│ 群組清單      │  群組 #3（3 張，相似度 97%）                     │
│ ▣ #1 2張 完全 │  ┌────────┐ ┌────────┐ ┌────────┐              │
│ ▣ #2 4張 95%  │  │ 縮圖   │ │ 縮圖   │ │ 縮圖   │              │
│ ▶ #3 3張 97%  │  │4000×3000│ │1920×1440│ │4000×3000│              │
│   ...         │  │ 3.2 MB ★建議│ │ 0.8 MB │ │ 3.1 MB │              │
│              │  │[保留][刪除]│ │[保留][刪除]│ │[保留][刪除]│              │
│              │  │[開啟位置][預覽]│ ...                          │
│              │  [只保留建議的] [都保留：不是重複] [略過此組]       │
├──────────────┴───────────────────────────────────────────────┤
│ 已標記刪除 12 張，可釋放 38.4 MB              [套用變更…]        │
└──────────────────────────────────────────────────────────────┘
```

- 每張圖：保留、刪除、開啟檔案位置、預覽大圖。
- 每組：只保留建議的、都保留（不是重複）、略過此組。
- 按鈕只做標記，按「套用變更」後顯示確認對話框（張數、容量），確認後才動檔案。
- 刪除預設移到資源回收筒；另一選項是移到指定的 `_duplicates` 資料夾。
- 掃描在背景執行緒進行，透過 channel 回報進度，可中途取消（`AtomicBool`），UI 不會卡住。

## 5. 開發階段

| 階段 | 內容 | 完成標準 |
|---|---|---|
| **M0 環境** | 建 workspace，用 gpui-kit 開出視窗 | Windows 上能編譯並顯示視窗，中文檔名顯示正常 |
| **M1 核心** | scan / hash / group + CLI | 用程式產生的測試圖片：縮放、重新壓 JPEG、微調亮度的版本判為相似；不同圖不誤判 |
| **M2 GUI 基本** | 選資料夾、掃描進度、群組清單、縮圖 | 實際照片資料夾跑完整流程 |
| **M3 操作** | 保留／刪除按鈕、確認對話框、移到資源回收筒、操作記錄 | 檔案確實進入資源回收筒且可還原 |
| **M4 改進** | 雜湊快取（路徑＋大小＋修改時間為 key）、設定保存、排序、快捷鍵 | 重新掃描同資料夾明顯變快 |
| **M5 跨平台** | macOS／Linux 編譯驗證、GitHub Actions 三平台 CI、打包 | 三平台建置成功 |

### M0 結果（2026-12-19 完成）

- Windows 11 + Rust 1.100.1 (MSVC) 編譯成功，第一次完整建置約 5 分鐘，之後增量建置約 5 秒。
- 視窗、按鈕、資料夾選擇對話框、背景執行緒計數、關閉視窗即結束程式皆正常。
- 發現：
  - 預設字型 `.SystemUIFont` 依系統語言解析，在日文 / 韓文 Windows 上反斜線會顯示為 ¥ / ₩，這是該系統的正常表現。曾改成強制使用 `Microsoft JhengHei UI`，後來決定維持系統預設，以確保各語言都能正常顯示。
  - `PathPromptOptions::prompt` 在 Windows 上是對話框確認按鈕的文字，不是標題。
  - GPUI 的按鈕有提供 UI Automation（Invoke pattern），之後可用來做 Windows 上的自動化 UI 測試。

### M1 結果（2026-12-19 完成）

- **門檻校正**（`tests/similarity.rs`，12 組合成圖片 × 6 種版本）：

  | 版本 | 與原圖最大距離 |
  |---|---|
  | 完全相同的複本 | 0 |
  | 縮小一半 | 2 |
  | 重新壓成品質 60 的 JPEG | 4 |
  | 以 EXIF 標記轉向 90° | 4 |
  | 每個像素加亮 25（亮部被截到 255） | 8 |
  | 不同圖片之間（最小） | 22 |

  預設門檻定為 10，兩邊都有餘裕。
- **實際照片**（Windows 內建桌布 22 張，加上 3 張的縮小重壓版與複本、1 個損毀檔）：
  - 找到同一張桌布的 3840×2400 與 1920×1200 版本。
  - 發現 `Spotlight\img14.jpg` 與 `Windows\img0.jpg` 逐位元組相同。
  - 同主題中構圖相同、只有配色不同的桌布被判為相似（距離 4、6），即上面提到的顏色限制。
  - 29 張（多為 3840×2400）在 debug 版約 1.3 秒完成。
- 測試共 27 個（core 15 + 整合 5 + CLI 4 + app 3），全部通過。

### 感知雜湊可替換（M1 之後）

- 加入 `PerceptualHasher` trait，並以 dHash 驗證可以替換。
- 合成圖片校正（與上表相同的 12 組 × 6 種版本）：

  | 演算法 | 同一張圖的變形之間（最大） | 不同圖片之間（最小） | 預設門檻 |
  |---|---|---|---|
  | pHash | 8 | 22 | 10 |
  | dHash | 9 | 15 | 12 |

  pHash 重構前後的距離完全相同。
- 實際照片：dHash 把 11 張同主題的抽象桌布連鎖成一組，pHash 只把構圖相同的分在一起。dHash 只比較相鄰像素的明暗，對平滑漸層的圖區分力不足，因此預設維持 pHash，dHash 留作比較用。

## 6. 風險

- GPUI 尚未 1.0，API 會變動：用 `=` 釘版本，升級時 gpui-kit 與 gpui 一起升。
- Windows 首次編譯需要 MSVC 與 Windows SDK，gpui 首次建置時間長 —— M0 先驗證。
- 多張大尺寸照片同時解碼會佔大量記憶體：目前同時處理的張數等於 rayon 執行緒數（CPU 核心數），若記憶體不足再加上限制。
- `trash` crate 無人維護 —— 已用 trait 隔離。
