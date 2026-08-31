use std::cmp::Ordering;
use std::env;
use std::ffi::{CStr, CString, c_char, c_void};
use std::mem::transmute;
use std::ptr::null_mut;
use std::thread;
use std::time::Duration;

type CFIndex = isize;
type CFTypeRef = *mut c_void;
type CFStringRef = *mut c_void;
type CFArrayRef = *mut c_void;
type CFDictionaryRef = *const c_void;
type CFNumberRef = *const c_void;
type CFBooleanRef = *const c_void;
type CFNumberType = CFIndex;
type AXUIElementRef = *mut c_void;
type AXError = i32;
type Pid = i32;

const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
// CFNumber.h: kCFNumberSInt64Type is not an exported symbol, so use its
// enumerated value directly.
const K_CF_NUMBER_SINT64_TYPE: CFNumberType = 4;
const AX_ERROR_API_DISABLED: AXError = -25211;
const AX_ERROR_NO_VALUE: AXError = -25212;
const AX_ERROR_ATTRIBUTE_UNSUPPORTED: AXError = -25205;
const AX_VALUE_CGPOINT_TYPE: CFIndex = 1;
const CG_WINDOW_LIST_ON_SCREEN_ONLY: u32 = 1 << 0;
const CG_WINDOW_LIST_EXCLUDE_DESKTOP_ELEMENTS: u32 = 1 << 4;
const CG_NULL_WINDOW_ID: u32 = 0;
const NS_APPLICATION_ACTIVATE_IGNORING_OTHER_APPS: u64 = 1 << 1;
const PROC_PIDPATHINFO_MAXSIZE: u32 = 4096;

const AX_FOCUSED_APPLICATION: &str = "AXFocusedApplication";
const AX_WINDOWS: &str = "AXWindows";
const AX_FOCUSED_WINDOW: &str = "AXFocusedWindow";
const AX_MAIN_WINDOW: &str = "AXMainWindow";
const AX_ROLE: &str = "AXRole";
const AX_SUBROLE: &str = "AXSubrole";
const AX_TITLE: &str = "AXTitle";
const AX_MINIMIZED: &str = "AXMinimized";
const AX_MAIN: &str = "AXMain";
const AX_FOCUSED: &str = "AXFocused";
const AX_POSITION: &str = "AXPosition";
const AX_RAISE_ACTION: &str = "AXRaise";

const WINDOW_ROLE: &str = "AXWindow";
const STANDARD_WINDOW_SUBROLE: &str = "AXStandardWindow";
const EXCLUDED_SUBROLES: &[&str] = &[
    "AXDialog",
    "AXSystemDialog",
    "AXFloatingWindow",
    "AXSystemFloatingWindow",
];

// System-level processes whose layer-0 windows are not real application
// windows when searching for the application underneath Raycast.
const SYSTEM_OWNER_NAMES: &[&str] = &[
    "raycast",
    "dock",
    "windowmanager",
    "window server",
    "systemuiserver",
    "controlcenter",
    "notificationcenter",
    "spotlight",
    "loginwindow",
];

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRetain(cf: CFTypeRef) -> CFTypeRef;
    fn CFRelease(cf: CFTypeRef);
    fn CFGetTypeID(cf: CFTypeRef) -> usize;
    fn CFEqual(left: CFTypeRef, right: CFTypeRef) -> u8;
    fn CFStringGetTypeID() -> usize;
    fn CFArrayGetTypeID() -> usize;
    fn CFDictionaryGetTypeID() -> usize;
    fn CFBooleanGetTypeID() -> usize;
    fn CFNumberGetTypeID() -> usize;
    fn CFBooleanGetValue(boolean: CFBooleanRef) -> u8;
    fn CFStringGetLength(the_string: CFStringRef) -> CFIndex;
    fn CFStringGetCStringPtr(the_string: CFStringRef, encoding: u32) -> *const c_char;
    fn CFStringGetCString(the_string: CFStringRef, buffer: *mut c_char, buffer_size: CFIndex, encoding: u32) -> u8;
    fn CFStringCreateWithCString(alloc: *const c_void, c_str: *const c_char, encoding: u32) -> CFStringRef;
    fn CFArrayGetCount(the_array: CFArrayRef) -> CFIndex;
    fn CFArrayGetValueAtIndex(the_array: CFArrayRef, idx: CFIndex) -> CFTypeRef;
    fn CFDictionaryGetValue(the_dict: CFDictionaryRef, key: CFTypeRef) -> CFTypeRef;
    fn CFNumberGetValue(number: CFNumberRef, the_type: CFNumberType, value_ptr: *mut c_void) -> u8;
    static kCFBooleanTrue: CFBooleanRef;
    static kCFBooleanFalse: CFBooleanRef;
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXUIElementCreateSystemWide() -> AXUIElementRef;
    fn AXUIElementCreateApplication(pid: Pid) -> AXUIElementRef;
    fn AXUIElementGetPid(element: AXUIElementRef, pid: *mut Pid) -> AXError;
    fn AXUIElementCopyAttributeValue(element: AXUIElementRef, attribute: CFStringRef, value: *mut CFTypeRef) -> AXError;
    fn AXUIElementSetAttributeValue(element: AXUIElementRef, attribute: CFStringRef, value: CFTypeRef) -> AXError;
    fn AXUIElementPerformAction(element: AXUIElementRef, action: CFStringRef) -> AXError;
    fn AXValueGetValue(value: CFTypeRef, value_type: CFIndex, value_ptr: *mut c_void) -> u8;
    fn AXIsProcessTrusted() -> u8;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGWindowListCopyWindowInfo(option: u32, relative_to_window: u32) -> CFArrayRef;
    static kCGWindowOwnerPID: CFStringRef;
    static kCGWindowLayer: CFStringRef;
    static kCGWindowOwnerName: CFStringRef;
}

#[link(name = "Foundation", kind = "framework")]
unsafe extern "C" {
    // Linked so the NSRunningApplication class is registered in the runtime.
}

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> *mut c_void;
    fn sel_registerName(name: *const c_char) -> *mut c_void;
    fn objc_msgSend();
}

#[link(name = "proc")]
unsafe extern "C" {
    fn proc_pidpath(pid: Pid, buffer: *mut c_void, buffer_size: u32) -> i32;
}

#[derive(Clone, Copy)]
enum Direction {
    Next,
    Previous,
}

/// Resolves the focused application, retrying transient failures.
enum FocusResolution {
    Application(Cf),
    NotFound,
    ApiDisabled,
}

/// Owns a Core Foundation object with a +1 retain and releases it on drop.
struct Cf(CFTypeRef);

impl Cf {
    unsafe fn new(value: CFTypeRef) -> Option<Cf> {
        if value.is_null() {
            None
        } else {
            Some(Cf(value))
        }
    }

    fn as_ptr(&self) -> CFTypeRef {
        self.0
    }
}

impl Drop for Cf {
    fn drop(&mut self) {
        unsafe {
            CFRelease(self.0);
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CGPoint {
    x: f64,
    y: f64,
}

struct WindowEntry {
    element: Cf,
    title: String,
    minimized: bool,
    position: CGPoint,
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
        Err((status, message)) => result(status, &message),
    }
}

fn cycle(direction: Direction) -> Result<(), (&'static str, String)> {
    unsafe {
        // Raycast runs this helper as a child process, so accessibility trust
        // is inherited from Raycast itself.
        if AXIsProcessTrusted() == 0 {
            return Err(("ACCESSIBILITY_DENIED", String::new()));
        }

        let system = Cf::new(AXUIElementCreateSystemWide())
            .ok_or(("FAILED", "Could not access the accessibility system.".to_string()))?;

        let focused_application = match resolve_focused_application(system.as_ptr()) {
            FocusResolution::Application(application) => application,
            FocusResolution::ApiDisabled => return Err(("ACCESSIBILITY_DENIED", String::new())),
            FocusResolution::NotFound => return Err(("NO_FRONT_APP", String::new())),
        };

        let mut application_pid = 0;
        if AXUIElementGetPid(focused_application.as_ptr(), &mut application_pid) != 0 {
            return Err((
                "FAILED",
                "Could not identify the active application (process lookup failed).".to_string(),
            ));
        }
        debug(&format!("focused application pid: {application_pid}"));

        // When Raycast itself still owns the focus (for example right after the
        // user confirms a command), cycle the windows of the application that
        // is visible underneath Raycast instead.
        let (application, application_pid) =
            if process_path(application_pid).is_some_and(|path| is_raycast_path(&path)) {
                debug("focused application is Raycast; searching underneath it");
                let Some(underlying_pid) = underlying_application_pid(application_pid) else {
                    return Err(("NO_FRONT_APP", String::new()));
                };
                debug(&format!("underlying application pid: {underlying_pid}"));
                let element = AXUIElementCreateApplication(underlying_pid);
                (
                    Cf::new(element).ok_or((
                        "FAILED",
                        format!("Could not access the application windows for process {underlying_pid}."),
                    ))?,
                    underlying_pid,
                )
            } else {
                (focused_application, application_pid)
            };

        let mut entries = collect_candidate_windows(application.as_ptr())?;
        debug(&format!("candidate windows: {}", entries.len()));
        if entries.len() < 2 {
            return Err(("NO_OTHER_WINDOW", String::new()));
        }

        // Titles and positions stay stable across command runs while the
        // z-order changes after every switch, so sort by them to guarantee a
        // full, predictable cycle instead of bouncing between two windows.
        entries.sort_by(order_windows);

        let current = current_window_index(application.as_ptr(), &entries);
        let count = entries.len();
        let target_index = match direction {
            Direction::Next => current.map_or(0, |index| (index + 1) % count),
            Direction::Previous => {
                current.map_or(count - 1, |index| if index == 0 { count - 1 } else { index - 1 })
            }
        };
        debug(&format!("current index: {current:?}, target index: {target_index}"));

        let outcome = activate(application.as_ptr(), &entries[target_index], application_pid);
        debug(&format!("activation: {}", outcome.detail()));
        if outcome.denied() {
            Err(("FOREGROUND_DENIED", format!("Activation not confirmed ({})", outcome.detail())))
        } else {
            Ok(())
        }
    }
}

/// Resolves the application whose windows should be cycled. The accessibility
/// query can transiently fail while Raycast hands focus back to the previous
/// application, so fall back to the topmost application window on screen and
/// retry briefly before giving up.
unsafe fn resolve_focused_application(system: AXUIElementRef) -> FocusResolution {
    unsafe {
        for attempt in 0..10u32 {
            match copy_attribute(system, AX_FOCUSED_APPLICATION) {
                Ok(Some(application)) => return FocusResolution::Application(application),
                Ok(None) => debug("focused application attribute has no value"),
                Err(AX_ERROR_API_DISABLED) => return FocusResolution::ApiDisabled,
                Err(code) => debug(&format!("focused application query failed (AX error {code})")),
            }

            if attempt == 0
                && let Some(pid) = underlying_application_pid(0)
            {
                debug(&format!("fell back to the topmost application window (pid {pid})"));
                if let Some(application) = Cf::new(AXUIElementCreateApplication(pid)) {
                    return FocusResolution::Application(application);
                }
            }

            thread::sleep(Duration::from_millis(15));
        }
        FocusResolution::NotFound
    }
}

fn debug(message: &str) {
    if env::var_os("APP_WINDOW_CYCLER_DEBUG").is_some() {
        eprintln!("app-window-cycler: {message}");
    }
}

fn order_windows(left: &WindowEntry, right: &WindowEntry) -> Ordering {
    let by_title = left.title.to_lowercase().cmp(&right.title.to_lowercase());
    if by_title != Ordering::Equal {
        return by_title;
    }
    left.position
        .x
        .partial_cmp(&right.position.x)
        .unwrap_or(Ordering::Equal)
        .then(left.position.y.partial_cmp(&right.position.y).unwrap_or(Ordering::Equal))
}

unsafe fn collect_candidate_windows(
    application: AXUIElementRef,
) -> Result<Vec<WindowEntry>, (&'static str, String)> {
    unsafe {
        let windows = match copy_attribute(application, AX_WINDOWS) {
            Ok(Some(windows)) => windows,
            Ok(None) => return Ok(Vec::new()),
            Err(AX_ERROR_API_DISABLED) => return Err(("ACCESSIBILITY_DENIED", String::new())),
            Err(code) => {
                return Err((
                    "FAILED",
                    format!("Could not enumerate the application windows (AX error {code})."),
                ));
            }
        };

        if CFGetTypeID(windows.as_ptr()) != CFArrayGetTypeID() {
            return Ok(Vec::new());
        }

        let count = CFArrayGetCount(windows.as_ptr());
        let mut entries = Vec::new();
        for index in 0..count {
            let element = CFArrayGetValueAtIndex(windows.as_ptr(), index);
            if element.is_null() {
                continue;
            }

            if string_attribute(element, AX_ROLE).as_deref() != Some(WINDOW_ROLE) {
                continue;
            }

            // Skip dialogs and floating palettes, mirroring the tool-window and
            // owned-window filters of the Windows helper.
            let subrole = string_attribute(element, AX_SUBROLE);
            if subrole
                .as_deref()
                .is_some_and(|value| EXCLUDED_SUBROLES.contains(&value))
            {
                continue;
            }

            let title = string_attribute(element, AX_TITLE).unwrap_or_default();
            if title.trim().is_empty() && subrole.as_deref() != Some(STANDARD_WINDOW_SUBROLE) {
                continue;
            }

            entries.push(WindowEntry {
                element: Cf(CFRetain(element)),
                title,
                minimized: boolean_attribute(element, AX_MINIMIZED),
                position: window_position(element),
            });
        }

        Ok(entries)
    }
}

unsafe fn current_window_index(application: AXUIElementRef, entries: &[WindowEntry]) -> Option<usize> {
    unsafe {
        for attribute in [AX_FOCUSED_WINDOW, AX_MAIN_WINDOW] {
            if let Ok(Some(window)) = copy_attribute(application, attribute)
                && let Some(index) = entries
                    .iter()
                    .position(|entry| CFEqual(entry.element.as_ptr(), window.as_ptr()) != 0)
            {
                return Some(index);
            }
        }
        None
    }
}

/// Finds the process that owns the topmost regular application window,
/// skipping Raycast and system interface processes.
unsafe fn underlying_application_pid(excluded_pid: Pid) -> Option<Pid> {
    unsafe {
        let windows = Cf::new(CGWindowListCopyWindowInfo(
            CG_WINDOW_LIST_ON_SCREEN_ONLY | CG_WINDOW_LIST_EXCLUDE_DESKTOP_ELEMENTS,
            CG_NULL_WINDOW_ID,
        ))?;

        let count = CFArrayGetCount(windows.as_ptr());
        for index in 0..count {
            let info = CFArrayGetValueAtIndex(windows.as_ptr(), index);
            if info.is_null() || CFGetTypeID(info) != CFDictionaryGetTypeID() {
                continue;
            }

            let layer = dictionary_number(info, kCGWindowLayer).unwrap_or(0);
            if layer != 0 {
                continue;
            }

            let Some(owner_pid) = dictionary_number(info, kCGWindowOwnerPID) else {
                continue;
            };
            let owner_pid = owner_pid as Pid;
            if owner_pid <= 0 || owner_pid == excluded_pid || owner_pid == std::process::id() as Pid {
                continue;
            }

            if let Some(owner_name) = dictionary_string(info, kCGWindowOwnerName)
                && SYSTEM_OWNER_NAMES.contains(&owner_name.to_lowercase().as_str())
            {
                continue;
            }

            return Some(owner_pid);
        }

        None
    }
}

struct ActivationOutcome {
    raised: bool,
    frontmost_ever_matched: bool,
    last_frontmost_observed: Option<Pid>,
    window_confirmed: bool,
    expected_pid: Pid,
}

impl ActivationOutcome {
    /// Only positive evidence of failure counts: the raise itself failed, or
    /// the focus was observed elsewhere and never reached the target
    /// application. Slow or unreadable accessibility reporting is trusted
    /// after a successful raise instead of being falsely reported as blocked.
    fn denied(&self) -> bool {
        if !self.raised {
            return true;
        }
        self.last_frontmost_observed.is_some() && !self.frontmost_ever_matched
    }

    fn detail(&self) -> String {
        format!(
            "raise={}, frontmost={}, window={}",
            if self.raised { "ok" } else { "failed" },
            match self.last_frontmost_observed {
                Some(pid) if pid == self.expected_pid => "ok".to_string(),
                Some(pid) => format!("pid {pid}"),
                None => "unreadable".to_string(),
            },
            if self.window_confirmed { "ok" } else { "unconfirmed" },
        )
    }
}

unsafe fn activate(application: AXUIElementRef, target: &WindowEntry, application_pid: Pid) -> ActivationOutcome {
    unsafe {
        if target.minimized {
            set_boolean_attribute(target.element.as_ptr(), AX_MINIMIZED, false);
            thread::sleep(Duration::from_millis(30));
        }

        let raised = perform_action(target.element.as_ptr(), AX_RAISE_ACTION);
        set_boolean_attribute(target.element.as_ptr(), AX_MAIN, true);
        set_boolean_attribute(target.element.as_ptr(), AX_FOCUSED, true);
        activate_process(application_pid);

        // The window-level check is the only meaningful signal for same-app
        // switches, where the frontmost process never changes. Applications
        // that do not expose a focused window can only be checked by process.
        let verifies_focused_window = matches!(copy_attribute(application, AX_FOCUSED_WINDOW), Ok(Some(_)));

        let mut outcome = ActivationOutcome {
            raised,
            frontmost_ever_matched: false,
            last_frontmost_observed: None,
            window_confirmed: false,
            expected_pid: application_pid,
        };

        // Some applications (notably Electron apps) update their accessibility
        // state slowly, so give the window server a generous grace period.
        let mut attempts = 0u32;
        for _ in 0..20 {
            attempts += 1;
            if let Some(pid) = frontmost_pid() {
                outcome.last_frontmost_observed = Some(pid);
                if pid == application_pid {
                    outcome.frontmost_ever_matched = true;
                }
            }
            // AXMain on the target reflects the window server's real state and
            // is more dependable than the application-reported focused window.
            outcome.window_confirmed = !verifies_focused_window
                || boolean_attribute(target.element.as_ptr(), AX_MAIN)
                || focused_window_is(application, target);
            // On some hosts the system-wide focused-application query is never
            // readable; stop waiting for it once the window state confirms the
            // switch instead of running the whole grace period.
            let frontmost_readable = outcome.last_frontmost_observed.is_some();
            if outcome.window_confirmed
                && (outcome.frontmost_ever_matched || (!frontmost_readable && attempts >= 5))
            {
                return outcome;
            }
            thread::sleep(Duration::from_millis(25));
        }
        outcome
    }
}

unsafe fn focused_window_is(application: AXUIElementRef, target: &WindowEntry) -> bool {
    unsafe {
        matches!(copy_attribute(application, AX_FOCUSED_WINDOW),
            Ok(Some(window)) if CFEqual(window.as_ptr(), target.element.as_ptr()) != 0)
    }
}

unsafe fn frontmost_pid() -> Option<Pid> {
    unsafe {
        let system = Cf::new(AXUIElementCreateSystemWide())?;
        let application = copy_attribute(system.as_ptr(), AX_FOCUSED_APPLICATION)
            .ok()
            .flatten()?;
        let mut pid = 0;
        (AXUIElementGetPid(application.as_ptr(), &mut pid) == 0).then_some(pid)
    }
}

unsafe fn activate_process(pid: Pid) -> bool {
    unsafe {
        let class = objc_getClass(c"NSRunningApplication".as_ptr());
        if class.is_null() {
            return false;
        }

        let with_selector = sel_registerName(c"runningApplicationWithProcessIdentifier:".as_ptr());
        let with_application: unsafe extern "C" fn(*mut c_void, *mut c_void, Pid) -> *mut c_void =
            transmute(objc_msgSend as *const () as usize);
        let application = with_application(class, with_selector, pid);
        if application.is_null() {
            return false;
        }

        let activate_selector = sel_registerName(c"activateWithOptions:".as_ptr());
        let activate: unsafe extern "C" fn(*mut c_void, *mut c_void, u64) =
            transmute(objc_msgSend as *const () as usize);
        activate(application, activate_selector, NS_APPLICATION_ACTIVATE_IGNORING_OTHER_APPS);
        true
    }
}

unsafe fn copy_attribute(element: AXUIElementRef, attribute: &str) -> Result<Option<Cf>, AXError> {
    unsafe {
        let name = cf_string(attribute);
        let mut value: CFTypeRef = null_mut();
        match AXUIElementCopyAttributeValue(element, name.as_ptr(), &mut value) {
            0 => Ok(Cf::new(value)),
            AX_ERROR_NO_VALUE | AX_ERROR_ATTRIBUTE_UNSUPPORTED => Ok(None),
            code => Err(code),
        }
    }
}

unsafe fn string_attribute(element: AXUIElementRef, attribute: &str) -> Option<String> {
    unsafe {
        let value = copy_attribute(element, attribute).ok().flatten()?;
        cf_string_to_rust(value.as_ptr())
    }
}

unsafe fn boolean_attribute(element: AXUIElementRef, attribute: &str) -> bool {
    unsafe {
        match copy_attribute(element, attribute) {
            Ok(Some(value)) if CFGetTypeID(value.as_ptr()) == CFBooleanGetTypeID() => {
                CFBooleanGetValue(value.as_ptr()) != 0
            }
            _ => false,
        }
    }
}

unsafe fn set_boolean_attribute(element: AXUIElementRef, attribute: &str, value: bool) -> bool {
    unsafe {
        let name = cf_string(attribute);
        let boolean = if value { kCFBooleanTrue } else { kCFBooleanFalse };
        AXUIElementSetAttributeValue(element, name.as_ptr(), boolean.cast_mut()) == 0
    }
}

unsafe fn perform_action(element: AXUIElementRef, action: &str) -> bool {
    unsafe {
        let name = cf_string(action);
        AXUIElementPerformAction(element, name.as_ptr()) == 0
    }
}

unsafe fn window_position(element: AXUIElementRef) -> CGPoint {
    unsafe {
        let Ok(Some(value)) = copy_attribute(element, AX_POSITION) else {
            return CGPoint::default();
        };
        let mut point = CGPoint::default();
        if AXValueGetValue(value.as_ptr(), AX_VALUE_CGPOINT_TYPE, (&mut point as *mut CGPoint).cast()) != 0 {
            point
        } else {
            CGPoint::default()
        }
    }
}

unsafe fn cf_string(value: &str) -> Cf {
    unsafe {
        let c_string = CString::new(value).expect("attribute names contain no NUL bytes");
        let created = CFStringCreateWithCString(null_mut(), c_string.as_ptr(), K_CF_STRING_ENCODING_UTF8);
        Cf::new(created).expect("CoreFoundation could not create a string")
    }
}

unsafe fn cf_string_to_rust(value: CFTypeRef) -> Option<String> {
    unsafe {
        if value.is_null() || CFGetTypeID(value) != CFStringGetTypeID() {
            return None;
        }

        let direct = CFStringGetCStringPtr(value, K_CF_STRING_ENCODING_UTF8);
        if !direct.is_null() {
            return Some(CStr::from_ptr(direct).to_string_lossy().into_owned());
        }

        let length = CFStringGetLength(value);
        let mut buffer = vec![0u8; length as usize * 4 + 1];
        if CFStringGetCString(
            value,
            buffer.as_mut_ptr().cast(),
            buffer.len() as CFIndex,
            K_CF_STRING_ENCODING_UTF8,
        ) == 0
        {
            return None;
        }
        Some(CStr::from_ptr(buffer.as_ptr().cast()).to_string_lossy().into_owned())
    }
}

unsafe fn dictionary_number(dictionary: CFTypeRef, key: CFStringRef) -> Option<i64> {
    unsafe {
        let value = CFDictionaryGetValue(dictionary.cast_const(), key.cast());
        if value.is_null() || CFGetTypeID(value) != CFNumberGetTypeID() {
            return None;
        }
        let mut number = 0i64;
        (CFNumberGetValue(value.cast_const(), K_CF_NUMBER_SINT64_TYPE, (&mut number as *mut i64).cast()) != 0)
            .then_some(number)
    }
}

unsafe fn dictionary_string(dictionary: CFTypeRef, key: CFStringRef) -> Option<String> {
    unsafe {
        let value = CFDictionaryGetValue(dictionary.cast_const(), key.cast());
        if value.is_null() {
            return None;
        }
        cf_string_to_rust(value)
    }
}

unsafe fn process_path(pid: Pid) -> Option<String> {
    unsafe {
        let mut buffer = vec![0u8; PROC_PIDPATHINFO_MAXSIZE as usize];
        let length = proc_pidpath(pid, buffer.as_mut_ptr().cast(), buffer.len() as u32);
        if length <= 0 {
            return None;
        }
        Some(String::from_utf8_lossy(&buffer[..length as usize]).into_owned())
    }
}

fn is_raycast_path(path: &str) -> bool {
    path.rsplit('/')
        .next()
        .is_some_and(|filename| filename.eq_ignore_ascii_case("raycast"))
}

fn result(status: &str, message: &str) {
    println!(r#"{{"status":"{status}","message":"{message}"}}"#);
}
