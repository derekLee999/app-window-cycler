use std::env;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::thread;
use std::time::Duration;

type Bool = i32;
type Dword = u32;
type Handle = *mut c_void;
type Hwnd = *mut c_void;
type Lparam = isize;

const FALSE: Bool = 0;
const PROCESS_QUERY_LIMITED_INFORMATION: Dword = 0x1000;
const GWL_EXSTYLE: i32 = -20;
const WS_EX_TOOLWINDOW: isize = 0x00000080;
const WS_EX_APPWINDOW: isize = 0x00040000;
const GW_OWNER: u32 = 4;
const GW_HWNDNEXT: u32 = 2;
const GA_ROOTOWNER: u32 = 3;
const DWMWA_CLOAKED: Dword = 14;
const SW_SHOWNOACTIVATE: i32 = 4;
const SW_RESTORE: i32 = 9;

#[link(name = "user32")]
unsafe extern "system" {
    fn EnumWindows(callback: Option<unsafe extern "system" fn(Hwnd, Lparam) -> Bool>, state: Lparam) -> Bool;
    fn IsWindowVisible(window: Hwnd) -> Bool;
    fn IsWindow(window: Hwnd) -> Bool;
    fn IsIconic(window: Hwnd) -> Bool;
    fn GetWindowTextLengthW(window: Hwnd) -> i32;
    fn GetWindow(window: Hwnd, command: u32) -> Hwnd;
    fn GetAncestor(window: Hwnd, flags: u32) -> Hwnd;
    fn GetForegroundWindow() -> Hwnd;
    fn GetWindowThreadProcessId(window: Hwnd, process_id: *mut Dword) -> Dword;
    fn GetWindowLongPtrW(window: Hwnd, index: i32) -> isize;
    fn AttachThreadInput(attach: Dword, attach_to: Dword, should_attach: Bool) -> Bool;
    fn SetForegroundWindow(window: Hwnd) -> Bool;
    fn ShowWindowAsync(window: Hwnd, command: i32) -> Bool;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn OpenProcess(desired_access: Dword, inherit_handle: Bool, process_id: Dword) -> Handle;
    fn QueryFullProcessImageNameW(process: Handle, flags: Dword, path: *mut u16, size: *mut Dword) -> Bool;
    fn CloseHandle(handle: Handle) -> Bool;
    fn GetCurrentThreadId() -> Dword;
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmGetWindowAttribute(window: Hwnd, attribute: Dword, value: *mut c_void, size: Dword) -> i32;
}

#[derive(Clone, Copy)]
enum Direction {
    Next,
    Previous,
}

struct EnumerationState {
    application_path: String,
    windows: Vec<Hwnd>,
}

fn main() {
    let direction = match env::args().nth(1).as_deref() {
        Some("next") => Direction::Next,
        Some("previous") => Direction::Previous,
        _ => {
            result("FAILED", "Direction must be next or previous.");
            return;
        }
    };

    match cycle(direction) {
        Ok(()) => result("OK", ""),
        Err((status, message)) => result(status, message),
    }
}

fn cycle(direction: Direction) -> Result<(), (&'static str, &'static str)> {
    unsafe {
        let mut foreground = GetForegroundWindow();
        if foreground.is_null() {
            return Err(("NO_FRONT_APP", ""));
        }

        let mut application_path = process_path(process_id_for(foreground))
            .ok_or(("FAILED", "Could not identify the active application."))?;
        if is_raycast_path(&application_path)
            && let Some(underlying_window) = underlying_application_window(foreground)
        {
            foreground = underlying_window;
            application_path = process_path(process_id_for(foreground))
                .ok_or(("FAILED", "Could not identify the underlying application."))?;
        }
        let mut state = EnumerationState {
            application_path,
            windows: Vec::new(),
        };

        EnumWindows(Some(enumerate_window), (&mut state as *mut EnumerationState) as Lparam);
        state.windows.sort_unstable_by_key(|window| *window as usize);

        if state.windows.len() < 2 {
            return Err(("NO_OTHER_WINDOW", ""));
        }

        // Raycast on Windows can transiently hide the previously active app
        // window before starting a no-view command. Titled, ownerless windows
        // from the same executable are still open windows, so restore them
        // without activation before choosing the next target.
        let mut restored_hidden_window = false;
        for window in &state.windows {
            if IsWindowVisible(*window) == FALSE {
                ShowWindowAsync(*window, SW_SHOWNOACTIVATE);
                restored_hidden_window = true;
            }
        }
        if restored_hidden_window {
            thread::sleep(Duration::from_millis(12));
        }

        let current = state
            .windows
            .iter()
            .position(|window| *window == foreground)
            .or_else(|| {
                let root_owner = GetAncestor(foreground, GA_ROOTOWNER);
                state.windows.iter().position(|window| *window == root_owner)
            });

        let target_index = match direction {
            Direction::Next => current.map_or(0, |index| (index + 1) % state.windows.len()),
            Direction::Previous => current.map_or(state.windows.len() - 1, |index| {
                if index == 0 { state.windows.len() - 1 } else { index - 1 }
            }),
        };

        if activate(state.windows[target_index], &state.windows) {
            Ok(())
        } else {
            Err(("FOREGROUND_DENIED", ""))
        }
    }
}

unsafe fn underlying_application_window(start: Hwnd) -> Option<Hwnd> {
    unsafe {
        let mut window = GetWindow(start, GW_HWNDNEXT);
        while !window.is_null() {
            if IsWindowVisible(window) != FALSE
                && is_candidate_window(window)
                && let Some(path) = process_path(process_id_for(window))
                && !is_raycast_path(&path)
            {
                return Some(window);
            }
            window = GetWindow(window, GW_HWNDNEXT);
        }
        None
    }
}

fn is_raycast_path(path: &str) -> bool {
    path.rsplit(['\\', '/'])
        .next()
        .is_some_and(|filename| filename.eq_ignore_ascii_case("raycast.exe"))
}

unsafe extern "system" fn enumerate_window(window: Hwnd, state_pointer: Lparam) -> Bool {
    unsafe {
        if !is_candidate_window(window) {
            return 1;
        }

        let state = &mut *(state_pointer as *mut EnumerationState);
        if let Some(path) = process_path(process_id_for(window))
            && path.eq_ignore_ascii_case(&state.application_path)
        {
            state.windows.push(window);
        }
        1
    }
}

unsafe fn is_candidate_window(window: Hwnd) -> bool {
    unsafe {
        if GetWindowTextLengthW(window) == 0 || is_cloaked(window) {
            return false;
        }

        let style = GetWindowLongPtrW(window, GWL_EXSTYLE);
        let is_tool = style & WS_EX_TOOLWINDOW != 0;
        let is_explicit_app = style & WS_EX_APPWINDOW != 0;
        let has_owner = !GetWindow(window, GW_OWNER).is_null();
        is_explicit_app || (!is_tool && !has_owner)
    }
}

unsafe fn is_cloaked(window: Hwnd) -> bool {
    unsafe {
        let mut cloaked = 0i32;
        DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut i32).cast(),
            size_of::<i32>() as Dword,
        ) == 0
            && cloaked != 0
    }
}

unsafe fn process_id_for(window: Hwnd) -> Dword {
    unsafe {
        let mut process_id = 0;
        GetWindowThreadProcessId(window, &mut process_id);
        process_id
    }
}

unsafe fn process_path(process_id: Dword) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, process_id);
        if process.is_null() {
            return None;
        }

        let mut path = vec![0u16; 32_768];
        let mut length = path.len() as Dword;
        let succeeded = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut length) != FALSE;
        CloseHandle(process);

        succeeded.then(|| String::from_utf16_lossy(&path[..length as usize]))
    }
}

unsafe fn activate(target: Hwnd, windows_that_must_stay_visible: &[Hwnd]) -> bool {
    unsafe {
        if IsIconic(target) != FALSE {
            ShowWindowAsync(target, SW_RESTORE);
        }

        let foreground = GetForegroundWindow();
        let foreground_thread = GetWindowThreadProcessId(foreground, null_mut());
        let target_thread = GetWindowThreadProcessId(target, null_mut());
        let current_thread = GetCurrentThreadId();
        let mut attached_foreground = false;
        let mut attached_target = false;

        if foreground_thread != 0 && foreground_thread != current_thread {
            attached_foreground = AttachThreadInput(current_thread, foreground_thread, 1) != FALSE;
        }
        if target_thread != 0 && target_thread != current_thread && target_thread != foreground_thread {
            attached_target = AttachThreadInput(current_thread, target_thread, 1) != FALSE;
        }

        let requested = SetForegroundWindow(target) != FALSE;
        thread::sleep(Duration::from_millis(8));
        let actual = GetForegroundWindow();

        if attached_target {
            AttachThreadInput(current_thread, target_thread, FALSE);
        }
        if attached_foreground {
            AttachThreadInput(current_thread, foreground_thread, FALSE);
        }

        // Some hosts briefly mutate window visibility while a no-view command
        // finishes. Never allow a window that was visible at selection time to
        // remain hidden, and restore it without taking focus from the target.
        for _ in 0..6 {
            for window in windows_that_must_stay_visible {
                if IsWindow(*window) != FALSE && IsWindowVisible(*window) == FALSE {
                    ShowWindowAsync(*window, SW_SHOWNOACTIVATE);
                }
            }
            thread::sleep(Duration::from_millis(10));
        }

        requested && (actual == target || GetAncestor(actual, GA_ROOTOWNER) == target)
    }
}

fn result(status: &str, message: &str) {
    println!(r#"{{"status":"{status}","message":"{message}"}}"#);
}
