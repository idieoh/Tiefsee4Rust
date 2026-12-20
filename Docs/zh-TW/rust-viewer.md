# Tiefsee Rust 看圖原型

這是 Windows x64 的獨立看圖程式。關閉視窗就會結束程序，無須常駐，不會改動原版 Tiefsee 的設定或檔案關聯。原始碼在 [Rust](../../Rust)，原版 C# 與 TypeScript 仍可獨立建置。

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
| O 或拖放檔案 | 開啟圖片 |
| ←、→、Home、End | 同一資料夾的上一張、下一張、第一張、最後一張 |
| 滾輪、左鍵拖曳 | 以游標為中心縮放、平移 |
| 1、0、雙擊 | 原始尺寸、符合視窗、切換兩者 |
| R、P、B | 順時針旋轉、像素模式、淺色或深色背景 |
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
- 影片、壓縮檔瀏覽、PDF、詳細中繼資料面板及原版外掛尚未移植。

## 建置與驗證

使用 Windows x64、Rust stable（含 rustfmt 和 clippy）、PowerShell 7.2 以上及 7-Zip。使用 MSVC 工具鏈時請安裝 Visual Studio C++ 建置工具與 Windows SDK。在儲存庫根目錄執行下列命令。

```powershell
pwsh -File .\Rust\tools\build.ps1
.\Rust\dist\TiefseeRust.exe .\Tests\Tiefsee.Tests\TestData\colors.png
```

建置腳本依 Cargo.lock 取得相依套件，執行格式、Clippy、單元測試和 Release 建置，核對外部工具的 SHA-256，整理授權並執行格式測試。請保留執行檔旁的 `codecs` 和 `licenses` 目錄。單獨執行 cargo build 不會準備特殊格式解碼器。來源與授權詳見 [THIRD-PARTY.md](../../Rust/THIRD-PARTY.md)。

```powershell
pwsh -File .\Rust\tools\test-formats.ps1
& .\Rust\dist\TiefseeRust.exe --inspect .\Tests\Tiefsee.Tests\TestData\colors.jxl | Out-String
```

格式測試會核對首幀、指定動畫幀數、方向、透明度和部分樣本的中心色。設定測試使用 egui 輸入事件，檢查開關位置、顏色與動作，另用暫存目錄驗證偏好讀寫。

### 開發用效能測試

設定環境變數 `TIEFSEE_BENCH=1` 後，使用靜態圖片作為命令列參數並將輸出導向管線。此模式略過資料夾掃描及已儲存的加速偏好，在高畫質繪圖後讀回中心像素並結束。設定 `TIEFSEE_CPU=1` 可指定 CPU，`TIEFSEE_DX12=1` 可限制 GPU 後端為 DirectX 12。測試完請移除變數，程式依變數是否存在判斷是否啟用。

時間由 Rust main 開始計算，CPU 首次繪圖記錄於 GDI 呼叫返回時，GPU 讀回記錄於紋理取樣完成時。這些數值不含程序載入與桌面合成，也沒有清除系統快取。
