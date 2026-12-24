# Tiefsee Rust 原生檢視器

## Windows x64 Alpha

從 [v0.1.0-alpha.1 預發行頁面](https://github.com/idieoh/Tiefsee4Rust/releases/tag/v0.1.0-alpha.1) 下載 `TiefseeRust-v0.1.0-alpha.1-windows-x64.zip`。比對 `SHA256SUMS.txt` 後完整解壓縮，執行 `TiefseeRust.exe`。執行檔尚未簽章。一般圖片可離線開啟，檔案操作建議先用副本測試。

若需大型圖片預覽及 HEIC、JXL、PSD 等格式，請先安裝 7-Zip 並關閉檢視器。在解壓縮的程式資料夾中開啟 PowerShell 7，檢閱腳本後執行下列命令。

~~~powershell
pwsh.exe -NoProfile -File .\Install-Codecs.ps1
~~~

腳本會從 libvips 和 ImageMagick 的 GitHub 發行頁下載指定版本，核對 SHA-256 後解壓至 `codecs`，不修改 PATH 或登錄檔。成功後可刪除 `downloads` 內的壓縮檔。若系統原則限制執行腳本，仍可使用內建格式。也可依照隨附腳本中的官方網址下載並核對兩個檔案的 SHA-256，用 7-Zip 將 vips.zip 內的 vips-dev-8.19 資料夾解壓到 codecs，並將 magick.7z 內的檔案解壓到 codecs/magick。授權與來源見 [THIRD-PARTY.md](../../Rust/THIRD-PARTY.md)。

## 將 Tiefsee4Rust 設為 Windows 預設相片檢視器

### 從原生檢視器設定（0.1.0-alpha.2-dev 起）

1. 先將程式放在固定的本機資料夾。按 **S** → **關聯圖片副檔名**，可查看目前由這份執行檔開啟的格式。單純查看不會變更系統。
2. 按 **設為預設相片檢視器**。程式會把目前執行檔登錄為這個 Windows 帳戶的圖片檢視器候選項目，然後開啟「預設應用程式」。不需 PowerShell、管理員權限或常駐程式。
3. **Windows 10** 在「相片檢視器」下點「＋」或目前的程式，選 **Tiefsee4Rust**。**Windows 11** 在支援的版本會直接開啟應用程式的設定頁，其他版本請搜尋 **Tiefsee4Rust**，再按副檔名指定預設程式。
4. 切回 Tiefsee4Rust，面板會重新查詢 Windows 實際選用的執行檔。可按 **重新整理** 再確認。只有完整路徑符合這份執行檔的格式才會列入已設為預設的數量。取消系統選擇時，既有預設仍然有效。若 11 種格式都由目前的程式開啟，按鈕會顯示 **管理預設應用程式**。

[Windows 規定預設程式須透過系統介面選擇](https://learn.microsoft.com/windows/apps/develop/windows-integration/default-apps-platform)。若要還原，請在同一個設定頁面選回原本的檢視器。若電腦上有多份 Tiefsee4Rust，請從要長期保留的資料夾執行登錄，同一帳戶會共用這個候選項目。

### 已發布的 Alpha 1 或手動登錄

若清單裡已有 **Tiefsee4Rust**，直接從第 2 步開始。「Tiefsee」是原版，兩者可以並存。

1. **加入候選清單**。將整個程式資料夾放在長期使用的位置。[登錄工具 register-photo-viewer.ps1](../../Rust/tools/register-photo-viewer.ps1) 另附於開發分支，Alpha 1 ZIP 未包含此工具。從 GitHub 的檔案頁下載原始檔，存到 `TiefseeRust.exe` 旁。在該資料夾開啟 PowerShell 7，檢閱後執行以下命令。

   ~~~powershell
   pwsh.exe -NoProfile -File .\register-photo-viewer.ps1
   ~~~

2. **選為預設程式**。關閉並重新開啟 Windows「設定」→「應用程式」→「預設應用程式」。
   - **Windows 10** 在「相片檢視器」下點「＋」或目前的應用程式，選 **Tiefsee4Rust**。
   - **Windows 11** 在應用程式清單搜尋 **Tiefsee4Rust**，按需要將 `.jpg`、`.jpeg`、`.png` 等類型設為此程式。
3. **驗證**。在檔案總管分別雙擊一張 JPG 和一張 PNG。若只有部分格式用 Rust 版開啟，請在「預設應用程式」依副檔名逐一確認。也可在圖片上按右鍵，選「開啟檔案」→「選擇其他應用程式」，指定 `TiefseeRust.exe` 並選擇一律使用。

內建功能和腳本都只針對目前使用者登錄 `.jpg`、`.jpeg`、`.jpe`、`.jfif`、`.png`、`.apng`、`.bmp`、`.gif`、`.tif`、`.tiff`、`.webp`。不需要系統管理員權限，不改寫 Windows 的預設選擇。若已安裝額外解碼器，可另依需要為 HEIC、JXL 等格式指定同一個執行檔。`Install-Codecs.ps1` 只負責下載解碼器。

**更新或搬移**時，先把程式與 `codecs`、`licenses` 保存在一起。若執行檔路徑有變，請在新位置透過設定面板或腳本重新登錄。先前若曾用「選擇其他應用程式」直接指定舊 EXE，請在 Windows 中重新為該類型選取 **Tiefsee4Rust**，再確認實際開啟的程式路徑。

**還原**時，先回到同一個設定頁面，把相片檢視器及個別檔案類型選回原先使用的程式。若還想移除內建功能或腳本登錄的候選項目，在腳本所在的資料夾執行下列命令。程式與圖片會保留。

~~~powershell
pwsh.exe -NoProfile -File .\register-photo-viewer.ps1 -Unregister
~~~

另見 [Microsoft 的 Windows 預設應用程式說明](https://support.microsoft.com/zh-tw/windows/apps/change-default-apps-in-windows)。

## 從原始碼建置

預設建置產生 Windows x64 的 **Rust 原生版**，執行時不需要 WebView2、.NET、Node.js 或 Rust。啟動時只有原生視窗，關閉視窗就結束程序。請保留 `Rust/dist-native` 內的執行檔、`codecs` 和 `licenses` 三項。原始碼位於 [Rust](../../Rust)。

Rust 建置已移除相容模式、轉交舊程式的入口和原版建置腳本。即使開啟全部 Cargo features，Rust 仍然使用原生視窗。看圖、影片播放和文字編輯都在同一個程式中進行。原始碼樹保留上游 C#、TypeScript、測試資料和圖示供移植對照，Rust 只嵌入靜態圖示並使用測試樣本，無需編譯網頁介面。

## 空白視窗與記憶體

不帶檔案啟動時，使用與看圖相同的工具列與選單。空白畫面透過 GDI 分段繪製，不建立整張圖片快取或 GPU 裝置。中文字型以唯讀檔案映射載入，交給 egui 直接取用。第一次取得圖片才依加速偏好初始化 GPU。

空白視窗以啟動後閒置時的總工作集評分，採十進位 MB。總工作集包含程式與系統共用的記憶體頁。另列出私有工作集、私有認可量與啟動以來的總工作集峰值。私有認可量包含已認可但不一定在實體記憶體內的空間。

| 空白視窗總工作集 | 判定 |
| --- | --- |
| ≤ 20 MB | 完美（Perfect） |
| > 20 MB 且 ≤ 50 MB | 合格（Pass） |
| > 50 MB | 未達標（Fail） |

在未建立 PortableMode 的原生建置執行以下命令。測試使用暫時的個人設定路徑，啟動三次正常視窗，每次出現後等待 3 秒，採樣三次，各欄取其最大值。測試只關閉自己啟動的程序。任一輪總工作集超過 50 MB 時回傳失敗。測試需要 Windows 的 CIM 程序效能計數器。

~~~powershell
powershell.exe -NoProfile -File .\Rust\tools\test-idle.ps1
powershell.exe -NoProfile -File .\Rust\tools\test-idle.ps1 -Cpu
~~~

目標適用於未開檔的初始視窗。系統共用頁、字型、顯示縮放及首次載入可能影響數值。開圖後另需解碼、縮圖、動畫與顯示驅動程式使用的記憶體。例如 4000 × 3000 的 RGBA8 圖片光是一份像素就需要 48 MB。

## 開圖後的記憶體

一般本機單張圖片達 250 萬畫素且長邊超過 1600 像素時，適合視窗大小的檢視會保留長邊 1600 像素的預覽。部分無內嵌色彩設定檔、無旋轉且為 8 位元的 JPEG、PNG、BMP、TIFF，可由 Windows Imaging Component 直接縮放解碼。其餘符合條件的圖片先解碼，再用 Lanczos3 縮小，因此讀取峰值可能較高。SVG 依顯示用途分別光柵化。特大圖分塊、壓縮檔內頁、剪貼簿和網路圖片沿用各自的處理方式。縮圖列及清單累積至 16 筆、網格累積至 48 筆時優先清除畫面外的快取，保留可見項目。

放大超過預覽解析度、切換原尺寸或像素模式時，程式會在背景重讀原圖。縮回預覽可涵蓋的範圍後釋放原尺寸緩衝區。複製與匯出會取得原本解碼器能讀出的完整影格，原有格式限制仍適用。請保持來源檔可讀。若建立時間、修改時間或長度有變，請重新開啟圖片。高解析度視窗、像素模式、開啟縮圖列或匯出時可能需要更多記憶體。

在 Windows 上使用 PowerShell 7.2 以上，對含有 TiefseeRust.exe 和選配 codecs 的獨立測試目錄執行下列命令。每一張測試圖各放一個資料夾，能隔離鄰近圖片的縮圖成本。把圖片放在同一資料夾可另外測量縮圖列。

~~~powershell
$files = (Get-ChildItem -LiteralPath .\fixtures -Recurse -File).FullName
.\Rust\tools\test-open-memory.ps1 -Directory .\Rust\dist-native -Files $files -Seconds 3 -Runs 1 |
    Export-Csv .\open-memory.csv -Encoding utf8
~~~

腳本先用 --inspect 確認檔案可讀，再分別開啟 CPU 和自動加速視窗。Decoder 記錄完整解碼檢查所用的解碼器，預覽可能走不同路徑。GpuModule 僅代表偵測到相關模組，實際後端可透過下方的繪圖讀回測試確認。

| 欄位 | 單位為十進位 MB |
| --- | --- |
| ViewMB | 程式開啟約 3 秒後取最後半秒總工作集的中位數，子程序仍執行時延後採樣。較慢的檔案可增加 -Seconds。 |
| PeakMB | Windows 回報檢視器從啟動到讀值時的工作集峰值。 |
| PrivateCommitMB | 檢視器的私有認可量。 |
| ChildPeakMB | 同一 Windows 工作物件內，子程序工作集合計的取樣峰值。 |
| CombinedPeakMB | 同一時間檢視器及子程序的工作集合計峰值，可能重複計算共用頁。 |

腳本每次採樣後等待約 10 毫秒，短暫的峰值可能落在取樣之間。測量不包含獨立顯示記憶體，也不主動清空工作集。空白視窗的評分標準只適用於空白視窗。

## 設定 GPU 加速

按右上角的「設定」或鍵盤上的 S，切換「GPU 加速」。選擇會立即生效，保留目前圖片、縮放比例和位置，並存入 `%LOCALAPPDATA%\TiefseeRust\gpu.txt`。按 Esc 收起面板。右下角會顯示目前使用的繪圖方式。

| 選擇 | 開圖與縮放 |
| --- | --- |
| 開啟（預設） | 取得第一張圖片後才在背景初始化 wgpu，期間由 CPU 顯示圖片和工具列。先嘗試 DirectX 12，初始化失敗再嘗試 Vulkan，避免預先載入兩套驅動程式。 |
| 關閉 | 略過 GPU 初始化。由 CPU 縮放和合成介面，透過 Windows GDI 顯示。 |
| GPU 無法使用 | 若找不到相容的硬體、裝置初始化失敗或繪圖裝置中斷，當次切回 CPU。面板會顯示原因，下次啟動仍依已儲存的偏好嘗試。 |

兩條路徑共用同一套 egui 介面。開關沿用 [Tiefsee 設定頁](../../Www/scss/SettingWindow/SettingWindow.scss) 的主色、50 × 24 圓角外框與白色滑鈕。GPU 開關控制繪圖與縮放，兩種模式共用解碼器。

## 操作

| 操作 | 功能 |
| --- | --- |
| O 或拖放檔案 | 開啟圖片、影片、PDF、文件或支援的壓縮檔。拖放資料夾或多張圖片可開啟縮圖瀏覽 |
| M 或右鍵 | 功能選單，包含視窗置頂和重設變形 |
| G | 快速瀏覽，可切換縮圖與清單，依檔名正序或反序排列 |
| I | 圖片資訊，顯示 EXIF、GPS 欄位及 PNG 文字資料 |
| ←、→、Home、End | 上一張、下一張、第一張、最後一張。PDF 可用相同按鍵翻頁 |
| 滾輪、左鍵拖曳 | 以游標為中心縮放、平移 |
| 1、0、雙擊 | 原始尺寸、符合視窗、切換兩者 |
| R、L、H、V | 順時針旋轉、逆時針旋轉、水平翻轉、垂直翻轉 |
| P、B | 像素模式、淺色或深色背景 |
| 空白鍵、F11、F1 | 暫停或繼續動畫及影片、全螢幕、快捷鍵提示 |
| F2、F4、F5 | 檔案操作、檔案與資料夾面板、投影片 |
| Ctrl+D、Ctrl+C、Ctrl+V | 收藏與分類、複製目前影格、載入剪貼簿 |
| Ctrl+S、Ctrl+Z | 儲存文字或另存目前圖片為 PNG、復原最近一次重新命名（文字編輯時由編輯器處理） |

左側縮圖列與 G 的大量瀏覽共用縮圖快取。按 S 可切換繁體中文、簡體中文、英文、日文、俄文，部分錯誤訊息與中繼資料名稱仍沿用原文。進入「檢視與自動播放」可切換縮圖列、背景、像素模式、循環播放及投影片間隔。偏好和收藏儲存在 `%LOCALAPPDATA%\TiefseeRust\preferences.json`。各視窗儲存時會重新讀取最新設定，合併本視窗變更的欄位及收藏項目。若既有設定檔損壞，會保留檔案並提示儲存失敗。

若要使用便攜模式，請在 TiefseeRust.exe 旁建立名為 PortableMode 的資料夾後重開程式。程式會將 preferences.json、gpu.txt 和 QuickLook 的 preview.lock 放在該資料夾。此模式不會複製原先的設定。移除或改名後，下次啟動會再使用原本的使用者設定。各設定目錄的 QuickLook 分別協調。

按 S 選擇「工具列與快捷鍵」，可用上下箭頭重排工具列或取消勾選不常用的圖示。功能選單、全螢幕、設定和說明入口保持可用。展開「快捷鍵與滑鼠」可指定 F6 至 F10、F12、滑鼠上一頁、下一頁與中鍵的動作。勾選滾輪切換檔案後，按住 Ctrl 再捲動可縮放。選擇「套用並儲存」保留變更。

### 檔案與剪貼簿

- F2 可重新命名、另開視窗、在檔案總管顯示、拖曳檔案到其他程式或經確認後要求 Windows 移到資源回收筒。在 PDF 或壓縮檔中操作時，目標為整份檔案。重新命名保留副檔名，不覆蓋現有檔案。原生復原僅限目前視窗最近的重新命名，刪除後請使用 Windows 資源回收筒。
- 圖片複製與 PNG 匯出使用目前解碼的影格，保留旋轉及翻轉。一般本機靜態圖會依需要重讀原圖。超大圖分塊預覽、部分專業格式和 PDF 匯出可能低於原始解析度。F4 可篩選檔案和開啟子資料夾，排序可依名稱、副檔名、大小、建立、修改或存取時間。
- 拖入檔案總管的檔案或瀏覽器圖片時，使用 Windows OLE 接收複製操作。會依序嘗試檔案清單、PNG、HTML 內的 img src、網址及文字。只擷取 HTTPS 絕對網址，不執行 HTML。程式在連線讀取網址前先詢問。驗證過模擬的 Windows 拖放物件，仍需各瀏覽器及 Discord 實際操作測試，暫不支援 blob、data URL、需要登入的圖片與部分虛擬檔案。
- Ctrl+V 可開啟檔案、圖片、本機絕對路徑或 HTTPS 圖片直連。連線前會確認，最多讀取 32 MiB，停用 Cookie、自動驗證及重新導向。網路圖片只由內建記憶體解碼器讀取。線上搜圖可開啟五種搜尋網站，使用者自行在瀏覽器貼上圖片，程式不會直接傳送圖片。
- QuickLook 預設關閉。勾選並儲存後，保持看圖視窗開啟，在檔案總管或桌面選取檔案並按住空白鍵。程式在前景為檔案總管或桌面時偵測空白鍵，長按才查詢選取項目。預覽視窗會在放開時退出。多個視窗透過使用者目錄下的檔案鎖協調，僅由一個視窗處理預覽。未安裝常駐服務、鍵盤攔截器或登入啟動項目。

互動時，CPU 使用雙線性縮放，GPU 使用多層紋理取樣。停止操作約 100 毫秒後，靜止圖片使用 Lanczos3 細化。像素模式使用最近鄰取樣。

## 格式與限制

[解碼器](../../Rust/src/decode.rs) 列出 65 個候選副檔名。加裝上述解碼器後，下列 38 種副檔名在此版本的 [測試資料](../../Tests/Tiefsee.Tests/TestData) 中有樣本，共 63 個檔案通過首幀檢查。這只驗證樣本能開啟，無法涵蓋各種相機、壓縮方式、色彩描述檔或多頁文件。

| 類別 | 已測副檔名 |
| --- | --- |
| 一般圖檔及動畫 | JPG、PNG、APNG、GIF、WebP、BMP、TIF、ICO、SVG、QOI、TGA、PCX、XPM |
| 新式編碼與其他容器 | HEIC、AVIF、AVIFS、JXL、JP2、JPF、JXR、MPO、MNG |
| 繪圖及專業格式 | PSD、PSB、XCF、DNG、DCM、FITS、EXR、HDR、DDS、WMF |
| 其他點陣格式 | MIFF、OTB、PBM、PFM、PGM、PPM |

- GIF、APNG 和 WebP 支援動畫。僅局部變化的影格以基準影格和變動矩形儲存，支援透明像素及反向逐格檢視。動畫快取上限為 600 幀或 256 MiB，超過時僅保留首幀。特大 PNG、WebP 可能先走靜態預覽。
- 大型 JPEG、PNG、TIFF、WebP 和 BMP 超過 24 × 1024² 像素或任一邊超過 8192 時，優先用 libvips 產生最長邊 3072 的預覽。EXIF 方向正常且可見區在預算內時，放大後再讀取該區原圖。其他部分格式僅提供最長邊 8192 的預覽。
- SVG 以靜態方式繪製。PSD、PSB、XCF 顯示合成影像或預覽。多頁、多視角與其他動畫格式可能僅顯示首幀。顯示輸出為 8 位元 SDR，色彩管理尚未完整。
- JXR、HDP、WDP 使用 Windows WIC。RAW 目前只驗過合成 DNG 樣本。CLIP、AF、AFPHOTO、AFDESIGN 僅嘗試擷取檔案前 64 MiB 內的連續 PNG 預覽。
- 原生版使用 [Windows.Data.Pdf](https://learn.microsoft.com/uwp/api/windows.data.pdf.pdfdocument) 預覽 PDF。開啟 PDF 才會啟動背景讀取，G 可看頁面縮圖，I 可看頁碼。最多 10,000 頁，頁面長邊以 2400 像素繪製，縮圖長邊為 256 像素。尚未提供密碼輸入、文字選取、搜尋、表單和註解編輯。若系統無法提供 PDF 功能，會顯示錯誤，可繼續開啟其他圖片。
- ZIP、CBZ、7z、CB7 採唯讀預覽。支援的內部圖片副檔名見 [archive.rs](../../Rust/src/archive.rs)。每個項目解壓後最多 64 MiB，最多 50,000 個項目，7z 解壓後合計最多 2 GiB。只在記憶體讀取選定圖片及可見縮圖，不使用壓縮檔內的名稱建立檔案。暫不支援密碼、分卷及部分特殊壓縮方式。
- 圖片資訊按需讀取。一般檔案讀取前 32 MiB，長文字可能會被截斷。PNG 可顯示內嵌參數與 XMP 原文。另提供 EXIF 十進位座標、A1111、NovelAI、ComfyUI 和 InvokeAI 部分常見參數的摘要，保留原始欄位供核對。按「在地圖顯示」並同意傳送後，才會用預設瀏覽器開啟 OpenStreetMap，網址會包含拍攝座標。
- 媒體播放按需載入 Windows MFPlay。MP4、MOV、MKV、WebM、WMV、AVI 和音訊等能否播放取決於 Windows 支援的容器和編碼。可控制音量、靜音、進度、倍速和循環。缺少媒體功能或特定解碼器時，仍可開啟其他圖片。GPU 開關控制看圖繪製，媒體解碼由 Windows 負責。
- UTF-8 或含 BOM 的 UTF-16 文字可編輯與儲存，上限 4 MiB。編輯器會保留 BOM 和單一種類的換行符號，儲存前檢查外部修改。Markdown 支援基礎排版，超過 256 KiB 以純文字顯示。DOCX 和 PPTX 僅擷取內文，投影片依編號顯示，無法重現 Office 圖片、版面或動態效果。文件預覽不執行 HTML、指令碼和巨集。
- 尚未完整移植的部分包含原版外掛、完整外觀與任意組合鍵自訂、部分瀏覽器專用拖放格式、完整 AI 工作流程與內嵌地圖、所有檔案操作的復原、Office 版面、線上搜圖的直接上傳流程。Alpha 仍在測試中。

### 驗證範圍

- 內建相片檢視器登錄測試使用隨機命名的獨立測試機碼，不開啟 Windows 設定。在 `Rust` 目錄執行 `cargo test --release --locked --bin tiefsee-rust -- --ignored --exact associations::tests::isolated_registration`。一般測試會驗證面板按鈕、不同安裝路徑的辨識和腳本的格式清單。

- 原生 Rust 測試涵蓋 4K 空白畫面分段繪製、便攜設定、模擬拖放、圖示按鈕、縮圖列點選、雙色 GPU 開關、五種語系的標籤、工具列重排、快捷鍵對應、跨視窗收藏合併、座標檢查、文字存檔衝突、重新命名碰撞、AI 參數、頁面及縮圖。Microsoft Fluent 圖示授權與 Rust 相依套件授權隨程式附上。
- `test-native.ps1 -Gui` 包含 Markdown 視窗及 CPU 和 GPU 的 PDF、PNG 畫面讀回檢查。額外指定 `-VideoSample <本機無聲 MP4>` 可驗證影片解析度及播放進度。該測試不檢查影片逐幀色彩或音訊品質。
- QuickLook 的真實檔案總管互動、跨程式拖曳、系統剪貼簿、資源回收筒及線上操作仍需另行互動驗收。測試不讀取使用者私人剪貼簿、不刪除使用者檔案，也不會把圖片傳到網站。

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

### 限制 WebView2 的程序沙盒

在已安裝 WebView2 的 Windows x64 開發機上，可用 [test-webview-sandbox.ps1](../../Rust/tools/test-webview-sandbox.ps1) 驗證原生版。先完成一般建置，另外準備本機 Microsoft.Web.WebView2 SDK 的 x64 WebView2Loader.dll 作為對照。腳本會驗證對照檔案的 Microsoft 簽章。原生版的建置和執行都不需要這個 SDK。範例使用已解開的 NuGet 套件，請依實際位置指定檔案。

~~~powershell
$loader = '.\packages\Microsoft.Web.WebView2\runtimes\win-x64\native\WebView2Loader.dll'
pwsh -File .\Rust\tools\test-webview-sandbox.ps1 -Loader $loader
~~~

可加上 `-Directory` 指向另一份 dist-native、`-Runtime` 指定已安裝的 msedgewebview2.exe 或 `-VideoSample` 指定無聲 MP4。未提供影片時略過播放測試。

1. 沙盒外呼叫 WebView2 SDK 查詢本機 Runtime 版本，並確認可以暫停狀態建立 Runtime 程序，隨即結束該程序，不執行瀏覽器內容。
2. 在相同測試限制下，Windows 必須拒絕建立 Runtime 程序，且 [Rust 測試工具](../../Rust/examples/webview_guard.rs) 必須在偵測到該 Loader 的 DLL 載入事件時中止對照程序。任一對照失敗即停止。
3. 使用 [Windows Job Object](https://learn.microsoft.com/windows/win32/api/winnt/ns-winnt-jobobject_basic_limit_information) 將每個原生視窗或檢查程序限制為單一程序。測試工具從子程序初次執行前就接收 [Windows 偵錯事件](https://learn.microsoft.com/windows/win32/debug/debugging-events)，逐一檢查載入的 DLL。遇到已知 WebView2、Edge、CLR 模組或無法辨識路徑時，測試失敗。原生版測試清除繼承的 WEBVIEW2_ 環境變數。測試涵蓋空白視窗開關、PNG、ZIP、7z、PDF、Markdown 及 CPU、GPU 畫面讀回，GPU 不可用時可回退 CPU。
4. 特殊格式可能需要外部解碼。另開最多四個同時活動程序的工作，僅允許隨附的 magick.exe、vips.exe 和 Windows 系統目錄的 conhost.exe 成為子程序，並檢查這些程序的 DLL 事件。這一輪沿用完整格式樣本與像素檢查。

限制只套用到測試啟動的程序樹。此工具不移除系統檔案、不更改登錄或現有程序，亦不隨原生版出貨。它用來檢查相依性，不提供完整的檔案、登錄、網路或系統服務隔離。DLL 事件發生時檔案已映射，測試工具會中止程序，無法模擬檔案完全不存在時的所有行為。測試未涵蓋每一項互動操作。正式驗收仍應包含未安裝 WebView2 的 Windows。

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

### 開發用效能測試

設定環境變數 `TIEFSEE_BENCH=1` 後，使用靜態圖片作為命令列參數並將輸出導向管線。此模式不要求輸入焦點、忽略鍵盤滑鼠及拖放，略過資料夾掃描與個人偏好，在高畫質繪圖後讀回中心像素並結束。設定 `TIEFSEE_CPU=1` 可指定 CPU，`TIEFSEE_DX12=1` 可限制 GPU 後端為 DirectX 12。測試完請移除變數，程式依變數是否存在判斷是否啟用。

時間由 Rust main 開始計算，CPU 首次繪圖記錄於 GDI 呼叫返回時，GPU 讀回記錄於紋理取樣完成時。這些數值不含程序載入與桌面合成，也沒有清除系統快取。
