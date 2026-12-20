# Tiefsee Rust 看圖原型

預設建置產生 Windows x64 的 **Rust 原生版**，執行時不需要 WebView2、.NET、Node.js 或 Rust。啟動時只有原生視窗，關閉視窗就結束程序。請保留 `Rust/dist-native` 內的執行檔、`codecs` 和 `licenses` 三項。原始碼位於 [Rust](../../Rust)。

功能移植仍在進行。原生版停用啟動 WebView2 的程式碼，遇到尚未支援的檔案會顯示說明。開發用的相容版另外建置，兩者分開存放。

## 設定 GPU 加速

按右上角的「設定」或鍵盤上的 S，切換「GPU 加速」。選擇會立即生效，保留目前圖片、縮放比例和位置，並存入 `%LOCALAPPDATA%\TiefseeRust\gpu.txt`。按 Esc 收起面板。右下角會顯示目前使用的繪圖方式。

| 選擇 | 開圖與縮放 |
| --- | --- |
| 開啟（預設） | 先用 CPU 顯示圖片和工具列，同時在背景初始化 wgpu。就緒後使用 Vulkan 或 DirectX 12。 |
| 關閉 | 略過 GPU 初始化。由 CPU 縮放和合成介面，透過 Windows GDI 顯示。 |
| GPU 無法使用 | 若找不到相容的硬體、裝置初始化失敗或繪圖裝置中斷，當次切回 CPU。面板會顯示原因，下次啟動仍依已儲存的偏好嘗試。 |

兩條路徑共用同一套 egui 介面。開關沿用 [Tiefsee 設定頁](../../Www/scss/SettingWindow/SettingWindow.scss) 的主色、50 × 24 圓角外框與白色滑鈕。GPU 開關控制繪圖與縮放，兩種模式共用解碼器。

## 操作

| 操作 | 功能 |
| --- | --- |
| O 或拖放檔案 | 開啟圖片、PDF 或支援的壓縮檔。拖放資料夾或多張圖片可開啟縮圖瀏覽 |
| M 或右鍵 | 功能選單，包含視窗置頂和重設變形 |
| G | 快速瀏覽，可切換縮圖與清單，依檔名正序或反序排列 |
| I | 圖片資訊，顯示 EXIF、GPS 欄位及 PNG 文字資料 |
| ←、→、Home、End | 上一張、下一張、第一張、最後一張。PDF 可用相同按鍵翻頁 |
| 滾輪、左鍵拖曳 | 以游標為中心縮放、平移 |
| 1、0、雙擊 | 原始尺寸、符合視窗、切換兩者 |
| R、L、H、V | 順時針旋轉、逆時針旋轉、水平翻轉、垂直翻轉 |
| P、B | 像素模式、淺色或深色背景 |
| 空白鍵、F11、F1 | 暫停或繼續動畫、全螢幕、快捷鍵提示 |

互動時，CPU 使用雙線性縮放，GPU 使用多層紋理取樣。停止操作約 100 毫秒後，靜止圖片使用 Lanczos3 細化。像素模式使用最近鄰取樣。

## 格式與限制

[解碼器](../../Rust/src/decode.rs) 列出 65 個候選副檔名。下列 38 種副檔名在此版本的 [測試資料](../../Tests/Tiefsee.Tests/TestData) 中有樣本，共 63 個檔案通過首幀檢查。這只驗證樣本能開啟，無法涵蓋各種相機、壓縮方式、色彩描述檔或多頁文件。

| 類別 | 已測副檔名 |
| --- | --- |
| 一般圖檔及動畫 | JPG、PNG、APNG、GIF、WebP、BMP、TIF、ICO、SVG、QOI、TGA、PCX、XPM |
| 新式編碼與其他容器 | HEIC、AVIF、AVIFS、JXL、JP2、JPF、JXR、MPO、MNG |
| 繪圖及專業格式 | PSD、PSB、XCF、DNG、DCM、FITS、EXR、HDR、DDS、WMF |
| 其他點陣格式 | MIFF、OTB、PBM、PFM、PGM、PPM |

- GIF、APNG 和 WebP 支援動畫。動畫快取上限為 600 幀或 256 MiB，超過時僅保留首幀。特大 PNG、WebP 可能先走靜態預覽。
- 大型 JPEG、PNG、TIFF、WebP 和 BMP 超過 24 × 1024² 像素或任一邊超過 8192 時，優先用 libvips 產生最長邊 3072 的預覽。EXIF 方向正常且可見區在預算內時，放大後再讀取該區原圖。其他部分格式僅提供最長邊 8192 的預覽。
- SVG 以靜態方式繪製。PSD、PSB、XCF 顯示合成影像或預覽。多頁、多視角與其他動畫格式可能僅顯示首幀。顯示輸出為 8 位元 SDR，色彩管理尚未完整。
- JXR、HDP、WDP 使用 Windows WIC。RAW 目前只驗過合成 DNG 樣本。CLIP、AF、AFPHOTO、AFDESIGN 僅嘗試擷取檔案前 64 MiB 內的連續 PNG 預覽。
- 原生版使用 [Windows.Data.Pdf](https://learn.microsoft.com/uwp/api/windows.data.pdf.pdfdocument) 預覽 PDF。開啟 PDF 才會啟動背景讀取，G 可看頁面縮圖，I 可看頁碼。最多 10,000 頁，頁面長邊以 2400 像素繪製，縮圖長邊為 256 像素。尚未提供密碼輸入、文字選取、搜尋、表單和註解編輯。若系統無法提供 PDF 功能，會顯示錯誤，可繼續開啟其他圖片。
- ZIP、CBZ、7z、CB7 採唯讀預覽。支援的內部圖片副檔名見 [archive.rs](../../Rust/src/archive.rs)。每個項目解壓後最多 64 MiB，最多 50,000 個項目，7z 解壓後合計最多 2 GiB。只在記憶體讀取選定圖片及可見縮圖，不使用壓縮檔內的名稱建立檔案。暫不支援密碼、分卷及部分特殊壓縮方式。
- 圖片資訊按需讀取。一般檔案讀取前 32 MiB，長文字可能會被截斷。PNG 可顯示內嵌參數與 XMP 原文。進階 AI 工作流程解析及地圖尚未移植。
- 影片、文字和 Markdown 編輯、收藏群組、檔案異動與復原、線上搜圖、QuickLook、原版外掛、多語系和完整介面自訂仍仰賴相容版。

## 建置與驗證

使用 Windows x64、Rust stable（含 rustfmt 和 clippy）、PowerShell 7.2 以上及 7-Zip。使用 MSVC 工具鏈時請安裝 Visual Studio C++ 建置工具與 Windows SDK。在儲存庫根目錄執行下列命令。

```powershell
pwsh -File .\Rust\tools\build.ps1
.\Rust\dist-native\TiefseeRust.exe .\Tests\Tiefsee.Tests\TestData\colors.png
```

建置腳本依 Cargo.lock 取得相依套件，執行格式、Clippy、單元測試和 Release 建置，核對外部工具的 SHA-256，整理授權並執行格式測試。請保留執行檔旁的 `codecs` 和 `licenses` 目錄。單獨執行 cargo build 不會準備特殊格式解碼器。來源與授權詳見 [THIRD-PARTY.md](../../Rust/THIRD-PARTY.md)。

```powershell
pwsh -File .\Rust\tools\test-formats.ps1
pwsh -File .\Rust\tools\test-native.ps1 -Gui
& .\Rust\dist-native\TiefseeRust.exe --inspect .\Tests\Tiefsee.Tests\TestData\colors.jxl | Out-String
```

格式測試會核對首幀、指定動畫幀數、方向、透明度和部分樣本的中心色。設定測試使用 egui 輸入事件，檢查開關位置、顏色與動作，另用暫存目錄驗證偏好讀寫。

[原生版測試](../../Rust/tools/test-native.ps1) 會檢查目錄與 Cargo 依賴，產生 ZIP 和 7z 樣本並驗證讀取結果，也會檢查 [兩頁測試文件](../../Rust/tests/pages.pdf) 的第一頁。單元測試另外檢查兩頁的方向、顏色、縮圖尺寸和頁碼範圍。加上 `-Gui` 會另開自動結束的測試視窗，限制子程序的 PATH，將 WebView2、.NET 位置指到不存在的目錄，抽查已載入模組並讀回畫面中心像素。此測試未解除安裝系統元件。正式發布前仍需在沒有 WebView2 的乾淨 Windows 環境執行開圖、縮放、切換 CPU、瀏覽縮圖與關閉測試。

### 在沒有開發工具的 Windows 電腦驗收

準備一個測試資料夾，保留以下目錄結構。只有執行驗收腳本才需要 `tools` 和 `tests`。將 `Tests/Tiefsee.Tests/TestData/colors.png` 複製到 `tests`，其他檔案取自 `Rust`。

```text
dist-native/   整個原生建置目錄
tests/colors.png
tests/pages.pdf
tools/test-native.ps1
```

在解壓後的測試資料夾執行下列命令。可使用 Windows PowerShell 5.1。攜帶式測試略過 Cargo 與 7-Zip，只使用隨附的測試資料和 Windows 的 ZIP 功能。開啟程式本身不需要執行腳本。

```powershell
powershell.exe -NoProfile -File .\tools\test-native.ps1 -Portable -Gui
```

每次驗收請記錄 Windows 版本、是否已安裝 WebView2、顯示卡和實際繪圖模式。Auto 與 DX12 在缺少相容裝置時允許回退 CPU。模組抽查和覆寫環境變數只能提供輔助證據。

### 開發用相容版

只有在要對照未移植的功能時，才需要依 [原版建置文件](building.md) 準備 .NET 10 SDK、Node.js、WASM 目標、wasm-pack 與 WebView2。相容版以 .NET apphost 啟動，不需要另建原版 C++ launcher。

```powershell
pwsh -File .\Rust\tools\build-full.ps1
.\Rust\dist\TiefseeRust.exe --full .\Tests\Tiefsee.Tests\TestData\colors.png
```

- 這個腳本明確啟用 `webview-compat` 功能，在 `Rust/dist/full` 編譯同一份 Fork 的 C#、TypeScript 和 WASM。相容版需 .NET 10 Desktop Runtime x64 與 WebView2。Office 文件預覽等功能還需要原版外掛，未隨附外掛。
- 快速檢視按 F4 開啟原版介面，或在功能選單直接選目標面板。相容版開啟非原生格式時會轉交原版介面。檔案選單的「用 Rust 快速檢視」可將圖片送回原生視窗。`--native` 限制本次視窗只使用原生功能。
- 相容版使用 `full/PortableMode` 獨立資料目錄，預設及重設時選用模式 2，開著的視窗共用程序，最後一個視窗關閉時退出。只有使用者另選模式 3 或 5 才會常駐。原生版沒有常駐模式。
- 設定 GPU 加速時，原生視窗立即切換。相容模式的新程序會繼承 CPU 偏好，已啟動的 WebView2 需在完整介面全部關閉後重新開啟。原生版與相容版各自保存其他設定。

### 開發用效能測試

設定環境變數 `TIEFSEE_BENCH=1` 後，使用靜態圖片作為命令列參數並將輸出導向管線。此模式略過資料夾掃描及已儲存的加速偏好，在高畫質繪圖後讀回中心像素並結束。設定 `TIEFSEE_CPU=1` 可指定 CPU，`TIEFSEE_DX12=1` 可限制 GPU 後端為 DirectX 12。測試完請移除變數，程式依變數是否存在判斷是否啟用。

時間由 Rust main 開始計算，CPU 首次繪圖記錄於 GDI 呼叫返回時，GPU 讀回記錄於紋理取樣完成時。這些數值不含程序載入與桌面合成，也沒有清除系統快取。
