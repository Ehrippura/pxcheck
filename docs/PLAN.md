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
| 移到資源回收筒 | `trash` 5.4（Windows、Linux） | crates.io 標示為 Unmaintained，只在 `dispose/recycle_bin.rs` 中使用並以 `Disposer` trait 包起來，必要時改用 Windows `IFileOperation`。Windows 上只回收、不會永久刪除；Windows 與 Linux 可以從資源回收筒還原。macOS 不使用，改為每個檔案執行一次系統的 `/usr/bin/trash`（macOS 15 起內建），在 Finder 中可以「還原」，但 pxcheck 無法從垃圾桶還原（見 M5 進度） |
| 操作記錄、快取、設定 | `jiff` 1.1（本地時間）、`dirs` 6（存放位置） | jiff 與 gpui-kit 使用同一版 |
| 設定檔 | `serde`、`serde_json` | 只在 app 中使用；雜湊快取用自訂的二進位格式，core 不需要 serde |

## 2. 專案結構

```
pxcheck/
├─ Cargo.toml                 # workspace
├─ .github/workflows/ci.yml   # 三平台的檢查、測試與打包
├─ packaging/
│  ├─ package.sh              # 建置 release 版並依平台打包到 dist/
│  ├─ macos/Info.plist        # pxcheck.app 的設定
│  └─ linux/pxcheck.desktop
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
│  │  ├─ sensitivity.rs       # 嚴格／一般／寬鬆三段門檻
│  │  ├─ thumbnail.rs         # 給介面用的縮圖
│  │  ├─ cache.rs             # 雜湊快取（路徑＋大小＋修改時間），存成二進位檔
│  │  ├─ dispose/             # 移走檔案與復原
│  │  │  ├─ mod.rs            # Disposer trait、移動前的檢查、dispose_all／restore_all
│  │  │  ├─ recycle_bin.rs    # 資源回收筒；Windows、Linux 用 trash，macOS 執行 /usr/bin/trash
│  │  │  └─ move_to_folder.rs # 移到指定資料夾（保留子資料夾結構，不覆蓋）
│  │  ├─ action_log.rs        # 操作記錄
│  │  ├─ error.rs             # 錯誤型別（由呼叫端翻譯）
│  │  └─ formats.rs           # 支援的副檔名
│  ├─ tests/similarity.rs     # 合成圖片的整合測試與門檻校正
│  ├─ tests/cache.rs          # 第二次分析沿用快取、檔案變更與刪除
│  └─ examples/make_samples.rs # 產生手動測試用的範例圖片
├─ crates/cli/                # 驗證演算法用的命令列工具
│  ├─ locales/cli.yml
│  └─ src/ main.rs  args.rs（參數）  report.rs（輸出文字）  progress.rs（進度行）
└─ crates/app/                # GPUI 主程式
   ├─ locales/app.yml         # 介面文字（目前只有 zh-TW）
   └─ src/
      ├─ main.rs              # 進入點，只負責初始化
      ├─ i18n.rs              # 語系設定；依平台選翻譯 key（platform_key）
      ├─ keymap.rs            # 動作與快捷鍵的對應、說明清單
      ├─ menu.rs              # 選單列（macOS）與結束程式
      ├─ window.rs            # 視窗建立與生命週期
      ├─ theme.rs             # 套用淺色／深色主題，跟隨系統時隨系統切換
      ├─ commands/            # 使用者操作流程（對話框 → 模型）
      │  ├─ folder.rs         # 選擇資料夾
      │  ├─ appearance.rs     # 切換淺色／深色
      │  ├─ disposal.rs       # 確認 → 移走檔案 → 顯示結果；復原的結果
      │  ├─ shortcuts.rs      # 快捷鍵說明
      │  └─ dialog.rs         # 對話框共用的按鈕
      ├─ model/               # 狀態 Entity 與背景工作，不產生介面文字
      │  ├─ scan/             # 工作階段
      │  │  ├─ mod.rs         # 資料夾、設定、分析狀態、取消、重新分組、標記
      │  │  ├─ navigation.rs  # 選取的群組與圖片、預覽
      │  │  └─ disposing.rs   # 移走檔案與復原
      │  ├─ results.rs        # 一次分析的結果與排序
      │  ├─ review.rs         # 每張圖的保留／刪除標記，以及要移走的檔案清單
      │  ├─ disposal.rs       # 移走的方式；在專用執行緒上移動檔案，完成後重新分組
      │  ├─ restore.rs        # 在專用執行緒上把上一次移走的檔案放回原處
      │  ├─ settings.rs       # 設定的讀寫
      │  ├─ appearance.rs     # 外觀的選項（跟隨系統／淺色／深色）
      │  ├─ paths.rs          # 操作記錄、快取、設定檔的位置
      │  ├─ preview.rs        # 大圖預覽的背景載入
      │  ├─ progress.rs       # 把背景執行緒的進度轉給介面
      │  └─ thumbnails.rs     # 縮圖快取與背景載入
      └─ views/               # 畫面，只負責繪製
         ├─ main_view.rs      # 根畫面，依狀態組合各元件
         ├─ shortcuts.rs      # 把快捷鍵的動作接到模型；快捷鍵說明清單
         ├─ toolbar.rs        # 選資料夾、含子資料夾、相似度、重新掃描／取消、外觀選單
         ├─ progress_panel.rs # 分析中的進度
         ├─ message_panel.rs  # 置中的訊息（尚未選資料夾、已取消、錯誤、沒有結果）
         ├─ group_list.rs     # 左側群組清單（只繪製看得到的列）與排序選單
         ├─ group_detail.rs   # 右側群組內容與整組的操作
         ├─ image_card.rs     # 群組中的一張圖與保留／刪除等按鈕
         ├─ preview_panel.rs  # 程式內的大圖預覽
         ├─ disposal_dialog.rs # 移走檔案的確認與結果、復原的結果內容
         ├─ failure_list.rs   # 無法處理的檔案
         ├─ status_bar.rs     # 底部摘要、快捷鍵、復原、標記刪除的數量與移走檔案
         └─ text.rs           # 把模型與核心的型別翻譯成文字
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

1. **掃描**：走訪資料夾（可選是否含子資料夾），依副檔名過濾，記錄路徑、大小、修改時間。app 會略過分析資料夾中的 `_duplicates`（移到資料夾時的目的地）。
2. **快取**：路徑、大小、修改時間都和上次相同的圖片，直接沿用上次的內容雜湊、尺寸與感知雜湊，不重新讀檔（見下面「雜湊快取」）。
3. **讀檔與雜湊**：其餘的圖片由 rayon 平行處理，每個檔案只讀一次：
   - 對內容算 blake3，相同的標為「完全相同」。blake3 每秒可處理數 GB，相對於解碼可忽略，所以全部都算，不先依檔案大小篩選。
   - 解碼 → 依 EXIF 方向轉正 → 算感知雜湊。預設的 pHash 是 64 位元：灰階、縮成 16×16、DCT、取 8×8 低頻、與中位數比較。
   - 無法解碼的檔案仍保留內容雜湊，可以和完全相同的檔案同組，並列為處理失敗。
4. **相似**：感知雜湊的 Hamming 距離小於等於門檻視為相似。
5. **分組**：兩兩比對 Hamming 距離，小於等於門檻者用 Union-Find 合併成群組。1 萬張約 5×10⁷ 次比對，一秒內可完成；超過約 5 萬張改用 BK-tree。Union-Find 會連鎖合併（A~B、B~C 但 A≁C），因此群組內顯示每張與建議保留者的距離。
6. **門檻**：每個演算法有自己的預設門檻（pHash 為 64 位元中差 10 位元以內，依 M1 測試校正）。介面提供嚴格／一般／寬鬆三段，分別是預設門檻的 0.5、1、1.5 倍（pHash 為 5、10、15）。分析完成後切換只重新分組，不重新讀檔。相似度顯示為 `1 - 距離 / 位元數`。
7. **建議保留**：解析度最高 > 檔案最大 > 修改時間最早 > 路徑最短。
8. **排序**：群組可依種類（完全相同在前）、可釋放的空間、張數、路徑排列，預設為種類。
9. **縮圖**：不在分析時產生，介面顯示某一組時才在背景載入該組（並預先載入下一組）。1 萬張圖的縮圖若全部保留會佔用數 GB 記憶體，而使用者一次只看一組。縮圖長邊 384px，最多保留 160 張，超過時移除最久沒看的。

### 雜湊快取

- 位置：`<快取資料夾>/pxcheck/cache/<演算法 id>.bin`（Windows 為 `%LOCALAPPDATA%\pxcheck\cache\phash.bin`）。每個演算法一個檔案，換演算法不會用到別的雜湊。
- 每張圖記錄大小、修改時間（到奈秒）、內容雜湊、尺寸、感知雜湊。大小或修改時間不同就重新讀檔。
- 無法解碼的圖片不存入快取，每次都重新讀（之後可能換了能解碼的版本）。
- 分析完成後才更新：移除這次掃描範圍內已經不存在的項目，再加入這次的結果；其他資料夾的項目保留。180 天沒有再看到的項目會被移除，避免檔案無限變大。取消的分析不更新。
- 二進位格式：開頭是 `PXCHASH\0` 與版本號，以 little-endian 寫入。檔案損壞、版本或演算法不同時視為空的快取，不會中斷分析。寫入時先寫暫存檔再改名，寫到一半中斷不會留下損壞的檔案。
- CLI 用 `--cache <檔案>` 指定快取檔，沒指定就不使用快取。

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
- 不同演算法的雜湊長度不同時距離視為最大值，不會誤判為相似；雜湊快取以 `id()` 分檔。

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

- 每張圖：保留、刪除（再按一次取消）、用預設程式開啟（或雙擊縮圖）、顯示檔案位置。標記刪除的卡片為紅框、縮圖變淡；標記保留的為綠框。
- 每組：只保留建議的、全部保留（不是重複）、清除標記。前兩個做完會跳到下一組，群組清單跟著捲動。
- 群組清單：上方顯示已處理幾組，並可一鍵處理所有還沒處理過、內容完全相同的群組（只保留建議的）。相似但不完全相同的群組需要逐組確認，不提供一鍵處理。每一列顯示該組的狀態（刪除幾張、全部保留）。
- 按鈕只做標記，以檔案路徑記住；換相似度重新分組後仍然有效，但只有目前在群組中的圖片會被移走。換資料夾時清除。
- 群組清單右上角的選單可以改變排序（種類、可釋放的空間、張數、路徑），改變後仍停在原本選取的群組。
- 目前看的那張圖有外框。雙擊縮圖、按卡片上的放大按鈕或空白鍵，在右側開啟大圖預覽（長邊最多 3072px，背景載入）；預覽中可以切換上一張、下一張與標記保留／刪除，按 Esc 關閉。
- 按狀態列的移走按鈕後顯示確認對話框：張數、大小、移走的方式、檔案清單，以及會整組移走、不留任何一張的群組數。確認後才動檔案。
- 移走的方式（會記在設定中）：
  - 移到資源回收筒（預設）。
  - 移到分析資料夾中的 `_duplicates`：保留子資料夾結構（`a/b.jpg` → `_duplicates/a/b.jpg`），同名時加上「 (2)」等編號，不覆蓋。分析時略過這個資料夾。跨磁碟時先複製再刪除原檔。
- 移走每個檔案之前檢查：檔案還在、大小與修改時間和分析時相同、同一組要保留的檔案至少還有一個存在。不符合的略過，並在結果中說明原因。
- 處理中顯示進度，可以停止（目前的檔案處理完就停）。完成後以剩下的圖片重新分組，並顯示結果：移走幾張、釋放多少空間、沒有移走的檔案與原因、操作記錄的位置。
- 復原：結果對話框與狀態列有「復原」按鈕，把上一次移走的檔案放回原處，然後重新分析（有雜湊快取，很快）。
  - 原本的位置已經有檔案時不覆蓋；移走的檔案找不到時（例如已從資源回收筒清除）列出原因。
  - 資源回收筒：從清單中找出原本路徑相同、在移走之後刪除的項目，取最新的一個還原。macOS 無法從垃圾桶還原，不顯示復原按鈕，結果中說明可以在 Finder 的垃圾桶中「還原」。
  - 只能復原最後一次，換資料夾或再移一次後就不能復原前一次。
  - 從 `_duplicates` 放回後，因此變空的資料夾會一併移除。
- 操作記錄：`%LOCALAPPDATA%\pxcheck\actions.log`（其他平台為對應的本機資料夾），每處理一個檔案附加一行 tab 分隔的記錄：時間、方式（recycle-bin／move-to-folder）、結果（ok／skipped／failed／restored／restore-failed）、大小、路徑、目的地或原因。
- 移走與復原都在自己建立的執行緒上進行：Windows 上需要以 STA 模式初始化 COM，不適合在 GPUI 的背景工作（系統執行緒池）中進行。
- 分析在背景執行緒進行，進度寫入共用的狀態，介面每 100ms 讀取一次；可中途取消（`AtomicBool`），UI 不會卡住。
- 外觀：工具列右端的按鈕（淺色時為太陽、深色時為月亮）選擇跟隨系統（預設）、淺色、深色。分析或移動檔案期間也可以換。
- 設定：含子資料夾、相似度、排序、移走的方式、上次的資料夾、外觀，存在 `<設定資料夾>/pxcheck/settings.json`（Windows 為 `%APPDATA%\pxcheck\settings.json`），改變時立即寫入。讀不到或內容不認得時使用預設值。啟動時可以一鍵重新開啟上次的資料夾。

### 快捷鍵

焦點在主畫面時有效（按鈕不會搶走焦點；對話框關閉後焦點回到主畫面），結束程式例外，任何時候都有效。按 F1 或狀態列的「快捷鍵」顯示清單，按鈕的提示中也會顯示對應的按鍵。

| 按鍵 | 動作 |
|---|---|
| ↑ ↓ | 上一組／下一組 |
| ← → | 同一組的上一張／下一張 |
| K | 標記保留目前這張（再按一次取消） |
| D | 標記刪除目前這張（再按一次取消） |
| Enter | 只保留建議的，跳到下一組 |
| A | 全部保留，跳到下一組 |
| 空白鍵 | 開啟／關閉大圖預覽 |
| Esc | 關閉預覽；沒有預覽時取消分析或移動 |
| Ctrl+O（macOS 為 Cmd+O） | 選擇資料夾 |
| F5 | 重新掃描 |
| F1 | 快捷鍵說明 |
| Ctrl+Q（macOS 為 Cmd+Q） | 結束程式 |

## 5. 開發階段

| 階段 | 內容 | 完成標準 |
|---|---|---|
| **M0 環境** | 建 workspace，用 gpui-kit 開出視窗 | Windows 上能編譯並顯示視窗，中文檔名顯示正常 |
| **M1 核心** | scan / hash / group + CLI | 用程式產生的測試圖片：縮放、重新壓 JPEG、微調亮度的版本判為相似；不同圖不誤判 |
| **M2 GUI 基本** | 選資料夾、掃描進度、群組清單、縮圖 | 實際照片資料夾跑完整流程 |
| **M3 操作** | 保留／刪除按鈕、確認對話框、移到資源回收筒、操作記錄 | 檔案確實進入資源回收筒且可還原 |
| **M4 改進** | 雜湊快取（路徑＋大小＋修改時間為 key）、設定保存、排序、快捷鍵、程式內預覽、移到 `_duplicates`、復原上一次的移動 | 重新掃描同資料夾明顯變快 |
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

### M2 結果（2026-12-19 完成）

- 介面：選擇資料夾後直接開始分析；含子資料夾、相似度可隨時切換（前者重新分析，後者只重新分組）；分析中可取消。
- 實際照片資料夾（29 張）：跑完整流程，5 組群組與 M1 的 CLI 結果相同，縮圖、尺寸、大小、與建議保留者的關係都正確顯示。無法處理的檔案可在狀態列開啟清單。
- 相似度切換：嚴格（門檻 5）時同構圖換配色的桌布（距離 6）不再成組，剩 4 組；寬鬆（門檻 15）時加入更多同主題的桌布。切換時停在原本看的那張圖所在的群組。
- 580 張 4K 桌布（20 個子資料夾，debug 版）：進度條正常更新；取消後 2 秒內 CPU 使用降為 0，背景工作確實停止；完成後記憶體約 136 MB。
- 900 張合成圖片：約 1 秒完成，150 組，群組清單捲動順暢。
- 發現並修正：
  - YAML 中沒加引號的值，空白後的 `#` 會被當成註解而截斷（「群組 #1 …」只剩「群組」）。已加引號，並加入測試。
  - 新增測試：掃描程式碼中所有 `t!("key")`，確認每個 key 都有翻譯。
- 自動化測試：UI Automation 可以觸發一般按鈕，但 ButtonGroup 中的按鈕沒有 Invoke pattern，改用滑鼠點擊座標。

### M3 結果（2026-12-19 完成）

- 完成標準：用實際照片資料夾的複本操作，7 個檔案移到資源回收筒。在 Windows 的資源回收筒中都找得到，原本的位置正確；以資源回收筒的「還原」動作還原後，31 個檔案都回到原處，內容與原檔相同。
- 核心另有一個預設不執行的測試，會把暫存檔移到資源回收筒、從清單找到後還原：`cargo test -p pxcheck-core -- --ignored recycle_bin`。
- 實際照片（31 張，含 2 組完全相同的副本）：一鍵處理完全相同的群組、只保留建議的、單張標記保留／刪除都正確反映在卡片、群組清單與狀態列。移走後畫面更新為剩下的 24 張、4 組，並停在原本看的那組。
- 分析後才修改的檔案：略過不移動，結果顯示「檔案在分析後被修改過」，記錄寫入 `skipped`。
- 900 張合成圖片：連續按 150 次「只保留建議的」，標記 746 張。移到資源回收筒每個檔案約 2～3 ms，進度正常更新；中途停止後結果顯示移走 524 張、其餘 222 張沒有處理，資料夾剩 376 張，與記錄一致。之後全部還原。
- 發現並修正：
  - gpui-component 的 `DialogClose` 會撐滿整列，讓對話框中的按鈕寬度不一致，改用一般按鈕呼叫 `close_dialog`。
  - 自動跳到下一組時群組清單沒有跟著捲動，改成選取改變時捲動到看得到的位置。
- 沒有以自動化測試點擊「開啟」與「顯示檔案位置」（會在桌面開啟其他程式的視窗），這兩個按鈕直接使用 GPUI 的 `open_with_system`、`reveal_path`。

### M4 結果（2026-12-19 完成）

- **雜湊快取**（580 張 4K 桌布，其中 20 個損毀檔，release 版）：

  | | CLI | GUI（選擇資料夾到顯示結果） |
  |---|---|---|
  | 沒有快取（第一次） | 5.03 秒 | 5.6 秒 |
  | 沿用快取（關閉後重新開啟同一資料夾） | 0.02 秒 | 0.74 秒 |

  560 張沿用快取，20 個損毀檔每次重新讀取。結果（18 組、20 個無法處理）與沒有快取時相同。GUI 的時間包含建立介面與第一組的縮圖。
- **設定**：改成依可釋放的空間排序後重新啟動，排序維持不變；啟動畫面顯示上次的資料夾，一鍵重新開啟。
- **快捷鍵與預覽**：以鍵盤操作 ↓ → → D、空白鍵開啟預覽、→ K、Esc、F1、Enter，卡片外框、捲動、預覽中的標記都正確。關閉對話框後快捷鍵仍然有效。
- **移到 `_duplicates` 與復原**（實際照片資料夾，31 張）：
  - 8 張移到 `_duplicates`，子資料夾中的檔案移到 `_duplicates/副本/`；按 F5 重新掃描仍是 23 張，`_duplicates` 確實被略過。
  - 按狀態列的「復原」後 8 張都回到原處，回到 31 張、7 組。
  - 改成資源回收筒移走 4 張，在結果對話框按「復原」，4 張從資源回收筒回到原處。
  - 記錄中每個檔案都有 `ok` 與 `restored` 兩行。
- 測試共 67 個（core 40 + 快取 1 + 相似度 6 + CLI 5 + app 15），另有 1 個預設不執行的資源回收筒測試，現在也測試透過 `restore_all` 還原，全部通過。
- 發現並修正：
  - gpui-kit 只內嵌約 100 個預設圖示，其他 Lucide 圖示（例如 `ArrowDownWideNarrow`）會顯示成空白，排序按鈕改用 `SortDescending`。
  - 快捷鍵寫成 `secondary-o` 會在啟動時 panic（沒有指定平台時無法解析），改成依平台選 `ctrl-o`／`cmd-o`，並加入測試確認所有快捷鍵都能解析。
  - 從 `_duplicates` 放回後會留下空的資料夾（`_duplicates/副本/`），改成放回後移除因此變空的資料夾。再測一次，復原後 `_duplicates` 整個被移除。

### M5 驗證方式

完成標準是三平台建置成功，但建置成功看不出 macOS／Linux 上的實際行為，所以分三層驗證。M0～M4 在 Windows 上開發，M5 起改在 macOS 上開發。

**1. GitHub Actions**
- `windows-latest`、`macos-latest`（Apple Silicon）、`ubuntu-latest` 各一個 job：`cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、release 建置並上傳打包好的檔案。
- Ubuntu 先安裝 gpui 需要的系統套件（Vulkan、Wayland、X11、xkbcommon、fontconfig 等）。
- 資源回收筒的測試（`--ignored recycle_bin`）三個平台都執行；macOS 上的版本移到垃圾桶後以已知的路徑取回。
- 快取編譯結果（gpui 第一次完整建置要好幾分鐘）。私有 repo 的 macOS runner 較耗分鐘數，必要時限制觸發條件。

**2. 依平台而不同的地方**（目前的 `cfg` 都要逐一確認）
- 選擇資料夾的快捷鍵：macOS 為 Cmd+O，其他為 Ctrl+O（`keymap.rs`）。
- 復原：macOS 無法從垃圾桶還原，不顯示復原按鈕（`DisposalMethod::can_restore`）；Linux 要實際從 freedesktop Trash 還原成功。
- 檔案位置（`model/paths.rs`，`dirs`）：
  - macOS：設定與操作記錄在 `~/Library/Application Support/pxcheck/`，快取在 `~/Library/Caches/pxcheck/`。
  - Linux：`~/.config/pxcheck/`、`~/.local/share/pxcheck/`、`~/.cache/pxcheck/`（依 XDG 變數）。
- 介面文字：「資源回收筒」在 macOS 要改成「垃圾桶」。改成依平台選翻譯 key，並以測試確認每個平台用到的 key 都有翻譯。
- 字型維持系統預設，確認中文檔名正常顯示。

**3. 打包與實機操作**
- Windows：zip。release 版已不開主控台視窗（`windows_subsystem`），確認圖示與直接執行。
- macOS：.app（Info.plist、執行檔架構）。不簽署時第一次開啟會被 Gatekeeper 擋下。macOS 15 起在 Finder 按右鍵「開啟」已不能略過，要到「系統設定 › 隱私權與安全性」的「安全性」中按「強制打開」，或執行 `xattr -dr com.apple.quarantine pxcheck.app`（寫在 README）。CI 只建 arm64，Intel Mac 需要另外建 x86_64 或 universal。
- Linux：tar.gz 加上 .desktop 檔。
- macOS 實機檢查清單：
  - 視窗、中文檔名、系統字型正常，Retina 螢幕上清晰。
  - Cmd+O 開啟選擇資料夾的對話框；F1 清單中的按鍵正確。
  - 分析「桌面」「文件」「下載」中的資料夾時，macOS 會要求存取權限：允許後能分析，拒絕時顯示適當的錯誤。
  - 縮圖、預覽、排序、相似度切換。
  - 移到垃圾桶：文字是「垃圾桶」，檔案在垃圾桶中，pxcheck 不顯示復原按鈕。
  - 移到 `_duplicates` 再復原，檔案都回到原處。
  - 設定、快取、記錄寫到上面的位置；關閉後重新開啟同一資料夾明顯變快。
- Linux 實機：Windows 開發機上有 WSL2 Ubuntu，可以透過 WSLg 開視窗；或在 macOS 上用 Linux 虛擬機。可能的問題：
  - gpui 在 Linux 上用 wgpu，需要 Vulkan，WSLg 可能只有軟體繪製。
  - 選擇資料夾的對話框可能需要 xdg-desktop-portal。開不起來時，可以在 settings.json 寫入 `last_folder`，改用「重新開啟上次的資料夾」進入流程。
- Windows 實機：在 Windows 開發機上執行 CI 打包的 zip。M0～M4 用的 UI 自動化腳本（UI Automation 呼叫按鈕、座標點擊、按鍵、截圖）放在暫存資料夾，沒有放進 repo。
- 測試圖片不在 repo 中：合成圖片用 `cargo run -p pxcheck-core --example make_samples -- <資料夾> [組數]` 產生，實際照片用自己的照片資料夾的複本。

### M5 進度（2026-12-19，macOS 部分）

- 編譯：原本在 macOS 上有 3 個警告（只在 Windows／Linux 使用的還原程式），已移到只在這兩個平台編譯的模組。fmt、clippy（無警告）、67 個測試通過；改用 `/usr/bin/trash` 後為 70 個，另有 macOS 版的垃圾桶測試（`--ignored recycle_bin`）也通過。
- 平台用語：`i18n::platform_key` 依平台選 `<key>.windows/macos/linux`，測試檢查每個平台 key 都有翻譯。
- 選單：gpui 不會自動建立選單，原本 Cmd+Q 沒有作用。新增 `menu.rs`（「結束 pxcheck」⌘Q），對話框開啟時也有效；Windows／Linux 為 Ctrl+Q。
- 打包：.app 為 arm64、最低 macOS 15（Info.plist 的 `LSMinimumSystemVersion` 與建置時的 `MACOSX_DEPLOYMENT_TARGET`）、ad-hoc 簽署；以 `ditto --norsrc --noextattr` 壓縮，否則 zip 中會有 `._` 檔。加上下載標記後 `spctl --assess` 為 rejected。
- 實機檢查（打包好的 .app）：Retina、中文檔名、Cmd+O、F1、Cmd+Q、預覽、標記、相似度、排序、`_duplicates` 與復原都正常。735 張桌布 GUI 第一次 4.23 秒，重新啟動後開啟上次的資料夾 0.27 秒。
- 存取權限（「下載項目」）：用 Cmd+O 選資料夾時 macOS 視為同意，自動加入權限，不會詢問。在系統設定關閉後，從沒用對話框選過的資料夾顯示「沒有權限讀取這個資料夾」；選過的仍可讀取（授權記在資料夾的 `com.apple.macl`）。
- 移到垃圾桶：Finder 的選單項目是「還原」（不是「放回原處」）。
  - `trash` 預設請 Finder 以 AppleScript 移動，每個檔案約 185 ms（43 張 7.94 秒），全部可以「還原」。
  - NSFileManager 的 `trashItemAtURL` 約 6 ms（43 張 0.26 秒），但在 macOS 27 上同一個程序連續呼叫時，只有第一個檔案能「還原」（間隔 0／100／500 ms 都一樣；分成不同程序呼叫則每個都能）。
  - 一度取捨後選 NSFileManager（速度優先），介面說明可能無法「還原」。調查其他程式後改用 `/usr/bin/trash`，見下方。
  - 另以 Objective-C 寫測試工具（不在 repo）確認是系統的行為，不是 `trash` 或呼叫方式的問題。每種方式各移 4 個新檔案：
    | 方式 | 能還原到原處 | 時間 |
    |---|---|---|
    | `NSFileManager.defaultManager` 依序呼叫 | 只有第 1 個 | 第 1 個 130 ms，之後 0.5 ms |
    | 每次呼叫後讓 run loop 跑 1 秒 | 只有第 1 個 | |
    | 每次建立新的 `NSFileManager` | 只有第 1 個 | |
    | `NSWorkspace recycleURLs` 一次傳入 4 個 | 只有第 1 個 | 共 17 ms |
    | 每個檔案用一個新程序呼叫 | 全部 | 每個約 24 ms（含程序啟動） |
  - 第一次呼叫明顯較慢，之後的呼叫只是改名，看起來只有第一次記下原本的位置。
  - macOS 15 起內建的 `/usr/bin/trash`（只連結 Foundation）也一樣：一次傳入 4 個共 48 ms，只有第 1 個能還原；每個檔案執行一次，每次約 26 ms，4 個都能還原（以 Finder 右鍵選單確認）。
  - 沒有「完整磁碟取用權限」的程序無法列出或讀取 `~/.Trash`（包括 `.DS_Store`），但能以已知的路徑把項目移回原處。
- 其他程式在 macOS 上的做法（2026-12-20 查原始碼）：

  | 程式 | 做法 | Finder 能否還原 |
  |---|---|---|
  | yazi（Rust 終端機檔案管理） | `trash` 的 NsFileManager，同一個程序依序移動。另外自己解析 `~/.Trash/.DS_Store` 的 `ptbL`／`ptbN` 來瀏覽與還原垃圾桶。作者在 issue #4406 表示不打算自己寫 `.DS_Store` 來移到垃圾桶：格式沒有公開，Apple 隨時可能改 | 只有第一個 |
  | Mole（Mac 清理工具） | 每個路徑執行一次 `/usr/bin/trash`（逾時 30 秒）。沒有這個指令時直接改名移到 `~/.Trash` 或磁碟的 `.Trashes`（不記錄原位置），最後才用 Finder 的 AppleScript。理由是不經過 Finder，透過 SSH 操作時不會跳出無人能按的對話框 | 都能 |
  | czkawka（Rust 重複檔案工具） | `trash::delete` 的預設，每個檔案請 Finder 移動一次 | 都能，但慢 |
  | Zed（同樣使用 gpui） | 自己 fork 的 trash-rs，預設 NsFileManager；保存 `trashItemAtURL` 回傳的位置，在程式內以改名還原 | 只有第一個；程式內可以復原 |
  | Electron（VS Code 等） | `NSFileManager trashItemAtURL`，同一個程序 | 只有第一個 |
  | send2trash（dupeGuru 等） | pyobjc 呼叫 `NSFileManager trashItemAtURL`，同一個程序依序移動 | 只有第一個 |

  「只有第一個」是依本機實測推論，沒有實際執行這些程式。
- 採用的做法（2026-12-20）：像 Mole 一樣每個檔案執行一次 `/usr/bin/trash`，最低版本提高到 macOS 15，不需要其他退路。
  - 以絕對路徑傳入（`trash` 不支援 `--`，以 `-` 開頭的檔名會被當成選項）。失敗時 `trash` 結束碼為 5，並以 NSLog 印出 NSError；pxcheck 從中取出說明，例如 `The file “a.jpg” doesn’t exist.`。
  - `trash` crate 改為只在 Windows、Linux 編譯。打包時設定 `MACOSX_DEPLOYMENT_TARGET=15.0`，`pxcheck` 與 `pxcheck-cli` 的 minos 都是 15.0。
  - 實測（打包後的 .app）：
    - 6 張，檔名包含以 `-` 開頭、雙引號、日文：都移到垃圾桶，在 Finder 中逐一「還原」後回到原處，內容與原檔相同。
    - 43 張：第一個到最後一個移走相隔 836 ms，每個約 20 ms（Finder 7.94 秒、NSFileManager 0.26 秒）。在垃圾桶全選後「還原」，43 張都回到原處，內容相同。
    - 「下載項目」中的資料夾（以開啟面板選擇，取得權限）：子程序沿用 pxcheck 的權限，移動與「還原」都正常。
  - 介面改回說明「之後可以在 Finder 的垃圾桶中「還原」」；pxcheck 中仍不能復原。之後可以像 Zed 一樣保存移到垃圾桶後的位置（`trash -v` 會印出），讓 pxcheck 也能復原。
  - 子程序逐一呼叫 `trashItemAtURL`（例如以參數重新執行 pxcheck）速度相同，但要自己處理子程序，沒有採用。
- Gatekeeper：解壓後加上下載標記再開啟，顯示「未打開「pxcheck」」，按鈕只有「完成」與「丟到垃圾桶」；之後「系統設定 › 隱私權與安全性」中出現「已阻擋「pxcheck」以保護你的 Mac。」與「強制打開」按鈕（測試時沒有按）。
- 尚未完成：CI 在 GitHub 上執行、Linux 實機、Windows 上執行打包的 zip。

### 深色模式（M5 之後，2026-12-20）

- 畫面的顏色原本就都取自 gpui-component 的主題（`cx.theme()`），沒有寫死的顏色（卡片外圈不是目前的圖片時用透明色），所以只要切換主題。gpui-component 內建淺色與深色兩套，以 `Theme::change` 切換。
- 設定新增 `appearance`（`system`／`light`／`dark`，預設 `system`），讀到不認得的值時使用預設值。
- `theme.rs`：
  - 開啟視窗時（第一次繪製前）與使用者切換時套用。
  - macOS 另以 `cx.set_window_appearance` 設定 `NSApplication.appearance`，標題列跟著變；跟隨系統時設為 `None`。Windows 與 Linux 上沒有作用，標題列維持系統的樣式。
  - 以 `observe_window_appearance` 觀察視窗外觀，跟隨系統時隨系統切換。從指定的外觀改回跟隨系統時，視窗的外觀可能稍後才更新，也由這裡再套用一次。
- 實機檢查（macOS，系統為深色，debug 版，72 張合成圖片）：
  - 設定為淺色時啟動：畫面與標題列都是淺色。
  - 從選單切換淺色 → 深色 → 淺色 → 跟隨系統：每次都立即改變，標題列一起變，settings.json 立即寫入。改回跟隨系統後是深色。
  - 深色下的群組清單、卡片的保留／刪除框線與淡化的縮圖、狀態列、移走檔案的確認對話框、大圖預覽都清楚可讀。
  - 設定為跟隨系統、深色時重新啟動，啟動畫面就是深色。
- 沒有在程式執行中切換系統的外觀（會改到系統設定）。這會經過與「改回跟隨系統」相同的 `observe_window_appearance`。
- 測試共 70 個，數量不變（設定的兩個測試加上 `appearance` 的檢查）。

## 6. 風險

- GPUI 尚未 1.0，API 會變動：用 `=` 釘版本，升級時 gpui-kit 與 gpui 一起升。
- Windows 首次編譯需要 MSVC 與 Windows SDK，gpui 首次建置時間長 —— M0 先驗證。
- 多張大尺寸照片同時解碼會佔大量記憶體：目前同時處理的張數等於 rayon 執行緒數（CPU 核心數），若記憶體不足再加上限制。縮圖只載入正在看的群組，數量有上限。
- `trash` crate 無人維護 —— 只在 `dispose/recycle_bin.rs` 中使用（Windows、Linux），並以 `Disposer` trait 隔離。
- macOS 的 `/usr/bin/trash` 一次傳入多個檔案時只有第一個能在 Finder 中「還原」，所以每個檔案執行一次。這是 macOS 27 上的行為，系統更新後要重新確認。
- gpui-kit 只內嵌預設的一組圖示：使用新圖示前先確認在清單中，否則要自行加入圖示資源。
- 從資源回收筒復原依原本的路徑與刪除時間找項目：如果同一個路徑在移走後又被刪除過，會還原最新的那個。
- 「資源回收筒」是 Windows 的用語，macOS 為「垃圾桶」：M5 時依平台調整介面文字。
