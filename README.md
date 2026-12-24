English | [中文](README.zh_TW.md)

# Tiefsee4Rust

This development branch ports [Tiefsee4](https://github.com/hbl917070/Tiefsee4) to Rust on Windows x64. It uses a native window with egui, CPU rendering and optional GPU acceleration. The viewer runs without WebView2, .NET, Node.js or a resident process. Feature migration and testing are in progress.

[Download the Windows x64 Alpha](https://github.com/idieoh/Tiefsee4Rust/releases/tag/v0.1.0-alpha.1). Extract the ZIP and run `TiefseeRust.exe`. Optional codecs for large images and additional formats can be downloaded separately using `Install-Codecs.ps1` and 7-Zip.

In development builds, press **S → Image file associations → Set as default photo viewer**, then confirm in Windows Settings. For the published Alpha 1, save [register-photo-viewer.ps1](Rust/tools/register-photo-viewer.ps1) next to `TiefseeRust.exe` and run it in PowerShell 7. Reopen Settings → Apps → Default apps and choose **Tiefsee4Rust** for photos. The script registers a candidate for the current user. Windows keeps your existing defaults until you select the viewer.

See [native viewer instructions and limitations (繁體中文)](Docs/zh-TW/rust-viewer.md) and [third-party notices](Rust/THIRD-PARTY.md). With a Windows x64 Rust toolchain, PowerShell 7.2 or later and 7-Zip installed, run these commands from the repository root.

~~~powershell
pwsh -File .\Rust\tools\build.ps1
.\Rust\dist-native\TiefseeRust.exe
~~~

Keep the entire `dist-native` directory together. Press O to open a file, G for the gallery or S for language and GPU settings. The upstream sources remain available for reference.

<details>
<summary>Original Tiefsee4 documentation and downloads for the upstream C# viewer</summary>

<p align="center">
<img width="120" align="center" src="Assets/tiefseeLogo.png">
</p>

<h1 align="center">
Tiefsee
</h1>

<p align="center">
<a target="_blank" href="https://github.com/hbl917070/Tiefsee4/blob/master/LICENSE"><img alt="GitHub" src="https://img.shields.io/github/license/hbl917070/Tiefsee4?style=for-the-badge"></a>
<a target="_blank" href="https://github.com/hbl917070/Tiefsee4/releases"><img alt="GitHub release (with filter)" src="https://img.shields.io/github/v/release/hbl917070/Tiefsee4?style=for-the-badge"></a>
<a target="_blank" href="https://github.com/hbl917070/Tiefsee4/releases"><img alt="GitHub all releases" src="https://img.shields.io/github/downloads/hbl917070/Tiefsee4/total?style=for-the-badge"></a>
<a target="_blank" href="https://github.com/hbl917070/Tiefsee4/commits/master"><img alt="GitHub last commit (branch)" src="https://img.shields.io/github/last-commit/hbl917070/TIefsee4/master?style=for-the-badge"></a>
</p>

<p align="center">
An open-source image viewer for Windows with powerful features and ease of use
</p>

<p align="center">
Website：<a href="https://hbl917070.github.io/aeropic/en/">hbl917070.github.io/aeropic</a>
</p>

<br>

## Download

> System requirements: 64-bit Windows 10 or Windows 11

### Current version：Tiefsee 4.3.4

 - <a href="https://apps.microsoft.com/store/detail/9N04QDXBNMCQ?launch=true&mode=full">
	<img src="https://get.microsoft.com/images/zh-tw%20dark.svg"/></a>

 - Download [Portable version](https://github.com/hbl917070/Tiefsee4/releases)


<br>

## Introduction

 - Support for many image formats: SVG, WebP, WebM, PSD, CLIP, HEIC, AVIF, QOI, and more.
 - Archive preview: View images inside compressed archives without extracting them.
 - Quick start: Tiefsee can be opened quickly as long as Tiefsee is not completely closed.
 - Quick Drag File: Drag and drop pictures directly to other programs for opening or uploading.
 - Open Web Image: You can drag and drop images from your browser or Discord directly into Tiefsee to open them.
 - Image Search: support sauceNAO, Yandex, Ascii2d, Google, Bing.
 - File Panel: Preview the pictures in the same folder.
 - Folder Panel: Show the list of folders and preview the pictures in the folders.
 - Information Panel: EXIF information, location where the picture was taken, AI drawing prompt (A1111, NovelAI, ComfyUI, InvokeAI).
 - Bulk View：Load multiple pictures at once and view them in a vertical scrolling manner.
 - QuickLook: Long press on the spacebar to preview the file selected on the desktop or in the folder.
 - Other additional features: PDF reader, MD editor, text file editor, docx and pptx readers.
 - Supported Languages: English, 中文, 简体中文, 日本語, Русский

![](Assets/windowTheme.jpg)

![](Assets/filePanel.jpg)

![](Assets/bulkView.webp)

![](Assets/openWebImage.webp)

<br>

## FAQ

### 1、What is the difference between the Store and Portable versions?

 - There is no functional difference between the Store and Portable versions
 - The Store version can be updated through the store and will not leave any data after Tiefsee is deleted
 - The Portable version requires the installation of [.NET 10 Desktop Runtime (x64)](https://dotnet.microsoft.com/en-us/download/dotnet/10.0) to run
 - The Portable version can use 'portable mode' by creating a `PortableMode` folder next to Tiefsee.exe, and all data will be stored inside

> If there are no special requirements, it is recommended to use the Store version

<br>

### 2、Why is the Store version larger than the Portable version?
The Store version packages the entire .NET runtime environment into the program during compilation, and Microsoft has not yet proposed an effective solution

<br>

### 3、Program displays `WebView2 must be installed to run this application` when starting
Possible reasons are:
 - WebView2 is not installed on the computer:「<a href="https://go.microsoft.com/fwlink/p/?LinkId=2124703">Click here</a>」 to download
 - WebView2 is installed but failed to install: Remove the old WebView2, then right-click on 'WebView2 installer' and run as administrator
 - WebView2 initialization error: Avoid special characters such as Chinese, Japanese, and Korean in the Tiefsee path

<br>

## Project Description
- Project Type: C# WinForm (.NET 10)
- Development Language：C#、TypeScript
- [Project Build Steps](Docs/en/building.md)

<br>

## Licenses

The Tiefsee4 project is open source under the [MIT license](/LICENSE).<br>
However, the extensions that are installed separately are not part of the Tiefsee4 project.<br>
They all have their own licenses!

</details>
