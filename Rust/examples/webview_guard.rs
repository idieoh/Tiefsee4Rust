//! Test-only runner for the native Windows viewer. No hooks, registry changes,
//! external process attachment or runtime files in the viewer distribution.
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::HashMap,
    env,
    ffi::{OsString, c_void},
    io,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::Command,
    ptr::null,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Storage::FileSystem::GetFinalPathNameByHandleW,
    System::{
        Diagnostics::Debug::*, JobObjects::*, LibraryLoader::*,
        ProcessStatus::K32GetMappedFileNameW, Threading::*,
    },
    UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE,
    },
};

fn checked(value: BOOL) -> io::Result<()> {
    if value == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn make_job(codecs: bool) -> Result<OwnedHandle> {
    // The job dies with this runner. No breakaway permission is granted.
    unsafe {
        let h = CreateJobObjectW(null(), null());
        if h.is_null() {
            return Err(io::Error::last_os_error().into());
        }
        let job = OwnedHandle::from_raw_handle(h);
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags =
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
        info.BasicLimitInformation.ActiveProcessLimit = if codecs { 4 } else { 1 };
        checked(SetInformationJobObject(
            h,
            JobObjectExtendedLimitInformation,
            (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            size_of_val(&info) as u32,
        ))?;
        Ok(job)
    }
}

// The CREATE_PROCESS / LOAD_DLL file handles belong to the debugger. Process
// and thread handles from debug events are instead reclaimed by Windows.
fn image_path(file: HANDLE, proc: HANDLE, base: *mut c_void) -> Result<PathBuf> {
    let mut path = vec![0u16; 32768];
    let mut n = 0;
    if !file.is_null() && file != INVALID_HANDLE_VALUE {
        let f = unsafe { OwnedHandle::from_raw_handle(file) };
        n = unsafe {
            GetFinalPathNameByHandleW(f.as_raw_handle(), path.as_mut_ptr(), path.len() as u32, 0)
        };
    }
    if n == 0 {
        n = unsafe { K32GetMappedFileNameW(proc, base, path.as_mut_ptr(), path.len() as u32) };
    }
    ensure!(
        n > 0 && (n as usize) < path.len(),
        "Could not identify image: {}",
        io::Error::last_os_error()
    );
    Ok(PathBuf::from(OsString::from_wide(&path[..n as usize])))
}
fn forbidden(path: &Path) -> bool {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    name.contains("webview2")
        || name.contains("embeddedbrowserwebview")
        || name.starts_with("msedge")
        || matches!(
            name.as_str(),
            "coreclr.dll" | "hostfxr.dll" | "mscoree.dll" | "clr.dll" | "tiefsee.exe"
        )
        || path
            .components()
            .any(|c| c.as_os_str().eq_ignore_ascii_case("EdgeWebView"))
}
#[derive(Default)]
struct Report {
    loads: usize,
    helpers: usize,
    media: bool,
    denied: Option<PathBuf>,
}
struct WindowCheck {
    pid: u32,
    closed: bool,
}
unsafe extern "system" fn close_viewer(hwnd: HWND, ctx: LPARAM) -> BOOL {
    // Only WM_CLOSE on the visible window of the newly created empty viewer.
    let check = unsafe { &mut *(ctx as *mut WindowCheck) };
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
    }
    if pid == check.pid
        && unsafe { IsWindowVisible(hwnd) != 0 && PostMessageW(hwnd, WM_CLOSE, 0, 0) != 0 }
    {
        check.closed = true;
        return 0;
    }
    1
}

fn monitor(cmd: &mut Command, helpers: &[PathBuf], idle: bool) -> Result<Report> {
    let job = make_job(!helpers.is_empty())?;
    let mut child = cmd
        .creation_flags(DEBUG_PROCESS)
        .spawn()
        .context("start test target")?;
    let start = Instant::now();
    let mut processes = HashMap::new();
    let mut report = Report::default();
    let mut check = WindowCheck {
        pid: child.id(),
        closed: false,
    };
    let mut started = false;
    let mut stopped = false;
    let mut event: DEBUG_EVENT = unsafe { std::mem::zeroed() };
    loop {
        ensure!(
            start.elapsed() < Duration::from_secs(if helpers.is_empty() { 25 } else { 120 }),
            "guard timeout"
        );
        if idle && !check.closed && start.elapsed() >= Duration::from_secs(3) {
            unsafe {
                EnumWindows(
                    Some(close_viewer),
                    (&mut check as *mut WindowCheck) as LPARAM,
                );
            }
        }
        if unsafe { WaitForDebugEvent(&mut event, 100) } == 0 {
            let err = io::Error::last_os_error();
            if err.raw_os_error() == Some(ERROR_SEM_TIMEOUT as i32) {
                continue;
            }
            return Err(err.into());
        }
        let pid = event.dwProcessId;
        let mut status = DBG_CONTINUE;
        // Windows suspends the target during event handling. Attach the job
        // before the first instruction and check each load before resuming.
        unsafe {
            match event.dwDebugEventCode {
                CREATE_PROCESS_DEBUG_EVENT => {
                    let e = event.u.CreateProcessInfo;
                    let image = image_path(e.hFile, e.hProcess, e.lpBaseOfImage)?;
                    if pid == child.id() {
                        checked(AssignProcessToJobObject(
                            job.as_raw_handle(),
                            child.as_raw_handle(),
                        ))
                        .context("assign test job")?;
                        started = true;
                    } else {
                        report.helpers += 1;
                        if !helpers.contains(&image) {
                            report.denied = Some(image);
                        }
                    }
                    processes.insert(pid, e.hProcess);
                }
                LOAD_DLL_DEBUG_EVENT => {
                    let e = event.u.LoadDll;
                    let proc = *processes
                        .get(&pid)
                        .context("unknown process in DLL event")?;
                    let path = image_path(e.hFile, proc, e.lpBaseOfDll)?;
                    report.loads += 1;
                    report.media |= path
                        .file_name()
                        .is_some_and(|name| name.eq_ignore_ascii_case("mfplay.dll"));
                    if forbidden(&path) {
                        report.denied = Some(path);
                    }
                }
                EXCEPTION_DEBUG_EVENT => {
                    let e = event.u.Exception;
                    if e.ExceptionRecord.ExceptionCode != EXCEPTION_BREAKPOINT
                        || e.dwFirstChance == 0
                    {
                        status = DBG_EXCEPTION_NOT_HANDLED;
                    }
                }
                EXIT_PROCESS_DEBUG_EVENT => {
                    processes.remove(&pid);
                }
                RIP_EVENT => bail!("Windows debug event error"),
                _ => {}
            }
            if !stopped && report.denied.is_some() {
                checked(TerminateJobObject(job.as_raw_handle(), 77))?;
                stopped = true;
            }
            checked(ContinueDebugEvent(pid, event.dwThreadId, status))?;
        }
        if started && processes.is_empty() {
            break;
        }
    }
    let exit = child.wait()?;
    ensure!(report.loads > 0, "no module events");
    ensure!(
        !idle || check.closed,
        "could not verify a visible blank viewer"
    );
    if report.denied.is_none() {
        ensure!(exit.success(), "test process failed: {exit}");
    } else {
        ensure!(
            exit.code() == Some(77),
            "unexpected exit after denied image: {exit}"
        );
    }
    Ok(report)
}

fn probe(exe: &Path, expect_denied: bool) -> Result<()> {
    ensure!(
        exe.file_name()
            .unwrap_or_default()
            .eq_ignore_ascii_case("msedgewebview2.exe"),
        "unexpected runtime"
    );
    // Baseline creation is suspended and never resumed. No browser profile,
    // UI or network activity is necessary to test the OS creation boundary.
    match Command::new(exe).creation_flags(CREATE_SUSPENDED).spawn() {
        Ok(mut suspended) => {
            suspended.kill()?;
            suspended.wait()?;
            ensure!(!expect_denied, "runtime creation unexpectedly succeeded");
            println!("Control: runtime can be created suspended outside job");
        }
        Err(e) => {
            ensure!(
                expect_denied && matches!(e.raw_os_error(), Some(5 | 1816)),
                "unexpected runtime error: {e}"
            );
            println!("Control: runtime creation blocked by Windows ({e})");
        }
    }
    Ok(())
}
fn loader(path: &Path) -> Result<()> {
    ensure!(
        path.file_name()
            .unwrap_or_default()
            .eq_ignore_ascii_case("WebView2Loader.dll"),
        "unexpected loader"
    );
    let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        let dll = LoadLibraryExW(
            wide.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if dll.is_null() {
            return Err(io::Error::last_os_error().into());
        }
        // The SDK declares GetAvailableCoreWebView2BrowserVersionString as
        // HRESULT (WINAPI *)(PCWSTR, LPWSTR*). Query the installed version,
        // without creating a browser profile or rendering any web content.
        type Version = unsafe extern "system" fn(*const u16, *mut *mut u16) -> i32;
        let query = GetProcAddress(
            dll,
            c"GetAvailableCoreWebView2BrowserVersionString"
                .as_ptr()
                .cast(),
        );
        let Some(address) = query else {
            FreeLibrary(dll);
            bail!("WebView2 SDK version export missing");
        };
        let version: Version = std::mem::transmute(address);
        let mut value = std::ptr::null_mut();
        let hr = version(null(), &mut value);
        let text = if value.is_null() {
            None
        } else {
            let result = windows::core::PWSTR(value).to_string().ok();
            windows::Win32::System::Com::CoTaskMemFree(Some(value.cast()));
            result
        };
        FreeLibrary(dll);
        ensure!(
            hr >= 0 && text.as_ref().is_some_and(|s| !s.is_empty()),
            "WebView2 SDK version query failed: 0x{hr:08x}"
        );
        println!(
            "Control: WebView2 API reports installed runtime {}",
            text.unwrap()
        );
    }
    Ok(())
}

fn main() -> Result<()> {
    let mut args = env::args_os().skip(1);
    let mode = args.next().context("missing test mode")?;
    let path = PathBuf::from(args.next().context("missing test path")?).canonicalize()?;
    if mode == "--probe-runtime" {
        return probe(&path, true);
    }
    if mode == "--probe-loader" {
        return loader(&path);
    }
    if mode == "--controls" {
        let dll = PathBuf::from(args.next().context("missing loader")?).canonicalize()?;
        probe(&path, false)?;
        loader(&dll)?;
        let runner = env::current_exe()?;
        let process = monitor(
            Command::new(&runner).arg("--probe-runtime").arg(path),
            &[],
            false,
        )?;
        ensure!(
            process.denied.is_none() && process.helpers == 0,
            "runtime probe failed"
        );
        let load = monitor(
            Command::new(&runner).arg("--probe-loader").arg(&dll),
            &[],
            false,
        )?;
        ensure!(
            load.denied.as_ref() == Some(&dll),
            "loader control did not stop at the expected DLL: {:?}",
            load.denied
        );
        println!("Control: guarded WebView2Loader.dll load terminated");
        return Ok(());
    }
    ensure!(
        path.file_name()
            .unwrap_or_default()
            .eq_ignore_ascii_case("TiefseeRust.exe"),
        "only TiefseeRust.exe can be tested"
    );
    let root = path.parent().context("no viewer directory")?;
    let mut cmd = Command::new(&path);
    cmd.current_dir(root);
    for (key, _) in env::vars_os() {
        if key
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("WEBVIEW2_")
        {
            cmd.env_remove(key);
        }
    }
    let mut allowed = vec![];
    match mode.to_str() {
        Some("--idle") => {
            ensure!(
                !root.join("PortableMode").exists(),
                "use a clean test package"
            );
            cmd.env_remove("TIEFSEE_BENCH").env(
                "LOCALAPPDATA",
                env::temp_dir().join(format!("Tiefsee-guard-{}", std::process::id())),
            );
        }
        Some("--strict") => {
            cmd.args(args);
        }
        Some("--formats") => {
            ensure!(
                args.next().as_deref() == Some(std::ffi::OsStr::new("--inspect")),
                "inspection only"
            );
            cmd.arg("--inspect").args(args);
            for helper in [
                "codecs/magick/magick.exe",
                "codecs/vips-dev-8.19/bin/vips.exe",
            ] {
                allowed.push(root.join(helper).canonicalize()?);
            }
            // Windows may launch a console host for a CREATE_NO_WINDOW
            // command line codec. Accept only the system's own executable.
            let mut system = [0u16; 32768];
            let n = unsafe {
                windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(
                    system.as_mut_ptr(),
                    system.len() as u32,
                )
            } as usize;
            ensure!(n > 0 && n < system.len(), "no system directory");
            allowed.push(
                PathBuf::from(OsString::from_wide(&system[..n]))
                    .join("conhost.exe")
                    .canonicalize()?,
            );
        }
        _ => bail!("unknown guard mode"),
    }
    let report = monitor(&mut cmd, &allowed, mode == "--idle")?;
    ensure!(
        report.denied.is_none(),
        "blocked image: {:?}",
        report.denied
    );
    eprintln!(
        "GUARD loads={} children={} mfplay={}",
        report.loads, report.helpers, report.media
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn runtime_paths_and_loaders_are_case_insensitive() {
        for path in [
            r"C:\libs\WEBVIEW2Loader.dll",
            r"C:\Microsoft\EdgeWebView\Application\VERSION\bridge.dll",
            "Microsoft.Web.WebView2.Core.dll",
            "EmbeddedBrowserWebView.dll",
            "msedge.dll",
            "coreclr.dll",
        ] {
            assert!(forbidden(Path::new(path)), "{path}");
        }
        for path in [
            r"C:\tests\webview2-project\windowscodecs.dll",
            "mfplay.dll",
            "Windows.Data.Pdf.dll",
            "d3d12.dll",
        ] {
            assert!(!forbidden(Path::new(path)), "{path}");
        }
    }
}
