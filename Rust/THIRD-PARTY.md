# 來源與授權

Rust 程式碼與上游專案共用根目錄的 [MIT 授權](../LICENSE)。獨立原生建置不包含 .NET 或 WebView2。建置和執行流程均不啟動舊版程式。以下紀錄用於重建、檢視來源及追蹤本機使用的相依套件。

## 沿用的程式碼

- [Tiefsee4，a2726cb](https://github.com/hbl917070/Tiefsee4/tree/a2726cb128ccb196903f85f55787fe0790aecc2e)，Copyright (C) 2021-2026 hbl917070。原本的 [Lanczos3 WGSL](https://github.com/hbl917070/Tiefsee4/blob/a2726cb128ccb196903f85f55787fe0790aecc2e/Www/ts/Tiefseeview/shaders/lanczos3.wgsl) 提供 sinc 與 Lanczos 權重函式的基礎。Rust 版更動了座標、取樣層級、透明邊界以及輸出格式。保留檔頭來源、專案原授權與測試樣本。建置時會複製完整授權到 dist-native/licenses/Tiefsee4-MIT.txt。
- 圖片副檔名依上游 [Config.ts](../Www/ts/Config.ts) 整理，增加 CR3 候選路徑。驗證用圖來自 [Tests/Tiefsee.Tests/TestData](../Tests/Tiefsee.Tests/TestData/README.md)。

- 原生工具列沿用上游專案 `Www/img/fluent` 與 `fluent-overrides` 內的 [Microsoft Fluent System Icons](https://github.com/microsoft/fluentui-system-icons) 和專案修改版。原圖示來源為 `@fluentui/svg-icons@1.1.345`。Rust 編譯時嵌入 SVG，繪製時替換主題色。隨附 [Microsoft MIT 授權](licenses/fluent-system-icons/LICENSE)。視窗圖示取自上游 Tiefsee 的 `Assets/logo.ico`。

## Rust 套件

以 [Cargo.lock](Cargo.lock) 的套件版本、來源與 checksum 為準。建置流程使用鎖定檔並保留套件原有的授權文件、NOTICE、字型許可與來源網址。未在套件根目錄附帶授權檔、但允許 Apache-2.0 的套件使用隨附的 Apache-2.0 條款，hexf-parse 的 [CC0-1.0](https://creativecommons.org/publicdomain/zero/1.0/legalcode) 另列。使用者系統上的中文字型僅在執行時讀取。

| 工作 | 主要來源 |
|---|---|
| 圖片解碼與動畫 | [image](https://github.com/image-rs/image)、[resvg](https://github.com/linebender/resvg) |
| 壓縮檔預覽 | [zip](https://github.com/zip-rs/zip2)（MIT）、[sevenz-rust2](https://github.com/hasenbanck/sevenz-rust)（Apache-2.0） |
| 圖片資訊 | [kamadak-exif](https://github.com/kamadak/exif-rs)（BSD-2-Clause）、[png](https://github.com/image-rs/image-png) |
| 文字、Markdown 和 Office 內文 | [pulldown-cmark](https://github.com/pulldown-cmark/pulldown-cmark)、[quick-xml](https://github.com/tafia/quick-xml) |
| 設定與 AI 資訊 | [serde](https://github.com/serde-rs/serde)、[serde_json](https://github.com/serde-rs/json) |
| 剪貼簿 | [arboard](https://github.com/1Password/arboard)、[clipboard-win 5.5.0](https://github.com/DoumanAsh/clipboard-win/tree/a71229f8eab05000491982a0e6b4b3e66b3e0c6c)。後者的 crate 未收錄授權檔，依該版本的 `.cargo_vcs_info.json` 取得 [BSL-1.0 原文](https://github.com/DoumanAsh/clipboard-win/blob/a71229f8eab05000491982a0e6b4b3e66b3e0c6c/LICENSE) 並隨程式附上 |
| 媒體播放 | 透過 windows-rs 呼叫 [Windows MFPlay](https://learn.microsoft.com/windows/win32/medfound/getting-started-with-mfplay)，只載入系統元件 |
| 系統字型唯讀映射 | [memmap2 0.9.12](https://github.com/RazrFalcon/memmap2-rs)（MIT 或 Apache-2.0） |
| CPU 縮放 | [fast_image_resize](https://github.com/Cykooz/fast_image_resize) |
| 原生視窗、介面與 GPU | [winit](https://github.com/rust-windowing/winit)、[egui](https://github.com/emilk/egui)、[wgpu](https://github.com/gfx-rs/wgpu) |
| Windows API、系統 WIC 與 PDF | [windows-rs](https://github.com/microsoft/windows-rs)。WIC 和 [Windows.Data.Pdf](https://learn.microsoft.com/uwp/api/windows.data.pdf.pdfdocument) 由 Windows 提供，沒有將其實作打包。兩頁純色 PDF 測試樣本由本專案建立 |

## 開啟特殊格式時使用的外部程式

本機完整建置會下載這些工具。Alpha 使用者可自行執行隨附的 Install-Codecs.ps1 下載。上游原始碼、建置配方和發行檔案可分別核對。下載檔的 SHA-256 必須符合 [prepare-codecs.ps1](tools/prepare-codecs.ps1) 固定的官方發行雜湊。程式直接呼叫專屬子目錄中的工具，沒有將它們連結進 Rust 執行檔。雜湊比對無法取代從原始碼進行的可重現建置驗證。

- [libvips v8.19.0](https://github.com/libvips/libvips/tree/v8.19.0)，核心為 LGPL-2.1-or-later。使用 [Windows 建置配方](https://github.com/libvips/build-win64-mxe/tree/v8.19.0) 的 [x64 all 發行包](https://github.com/libvips/build-win64-mxe/releases/tag/v8.19.0)。原始 LICENSE、README、versions.json 保留於 codecs/vips-dev-8.19。此版本含 [LibRaw](https://github.com/LibRaw/LibRaw)、[libheif](https://github.com/strukturag/libheif)、[libjxl](https://github.com/libjxl/libjxl) 等元件，另含有不同授權的相依程式庫。
- [ImageMagick 7.1.2-38](https://github.com/ImageMagick/ImageMagick/tree/66f4398441a0cdc08324962a98b0c472f7df0cee)，使用 [Windows Q16 HDRI x64 可攜版](https://github.com/ImageMagick/ImageMagick/releases/tag/7.1.2-38)。保留 LICENSE.txt、NOTICE.txt 和配套設定，依發行包內各元件的授權使用。

Alpha 壓縮包包含原生檢視器、操作說明、授權文件和選用下載腳本，不含上述外部解碼器的二進位檔。日後若要發布含上述工具的安裝包，須依實際包含的元件另行核對授權、標示和對應原始碼提供方式。
