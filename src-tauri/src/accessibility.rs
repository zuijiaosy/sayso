//! Best-effort AX queries. Never call these on the recording or UI thread.
use objc2_foundation::NSString;
use std::ffi::c_void;
use std::sync::{Arc, Mutex};

type Ref = *const c_void;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXUIElementCreateApplication(pid: i32) -> Ref;
    fn AXUIElementSetMessagingTimeout(element: Ref, seconds: f32) -> i32;
    fn AXUIElementCopyAttributeValue(element: Ref, key: Ref, value: *mut Ref) -> i32;
    fn AXUIElementCopyParameterizedAttributeValue(
        element: Ref,
        key: Ref,
        parameter: Ref,
        value: *mut Ref,
    ) -> i32;
    fn AXValueCreate(kind: u32, value: Ref) -> Ref;
    fn AXValueGetTypeID() -> usize;
    fn AXValueGetValue(value: Ref, kind: u32, out: *mut Range) -> u8;
    fn AXUIElementGetTypeID() -> usize;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFEqual(a: Ref, b: Ref) -> u8;
    fn CFGetTypeID(value: Ref) -> usize;
    fn CFRelease(value: Ref);
    fn CFNumberGetTypeID() -> usize;
    fn CFNumberGetValue(number: Ref, kind: isize, out: *mut c_void) -> u8;
    fn CFStringGetTypeID() -> usize;
}

/// One owned Create/Copy reference. No borrowed attributes escape.
#[derive(Debug)]
struct Owned(Ref);

// SAFETY: AX elements are CF proxies usable off the main thread. Ownership
// moves between workers; the mutex serializes access, and we do not impl Sync.
unsafe impl Send for Owned {}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: constructed only from a non-null +1 reference, released once.
        unsafe { CFRelease(self.0) }
    }
}

impl Owned {
    fn from_create_rule(ptr: Ref) -> Option<Self> {
        if ptr.is_null() {
            return None;
        }
        Some(Self(ptr))
    }

    fn element(self) -> Option<Self> {
        let ptr = self.0;
        // SAFETY: ptr is a live CF object; only AX elements receive AX calls.
        unsafe {
            (CFGetTypeID(ptr) == AXUIElementGetTypeID()
                && AXUIElementSetMessagingTimeout(ptr, 0.2) == 0)
                .then_some(self)
        }
    }

    fn attribute(&self, name: &str) -> Option<Self> {
        self.copy_attribute(name).ok()
    }

    fn copy_attribute(&self, name: &str) -> Result<Self, i32> {
        let key = NSString::from_str(name);
        let mut result = std::ptr::null();
        // SAFETY: NSString bridges to CFString and stays alive through the call.
        // The out pointer is initialized and the caller takes the Copy reference.
        let status = unsafe {
            AXUIElementCopyAttributeValue(self.0, (&*key as *const NSString).cast(), &mut result)
        };
        if status != 0 {
            return Err(status);
        }
        Self::from_create_rule(result).ok_or(-25212)
    }

    fn valid(&self) -> Option<()> {
        let _role = self.attribute("AXRole")?;
        Some(())
    }
}

#[derive(Debug)]
struct Focus {
    window: Owned,
    field: Owned,
}

fn may_copy_on_error(status: i32, trusted: bool) -> bool {
    trusted && matches!(status, -25205 | -25212)
}

fn trusted() -> bool {
    // SAFETY: AXIsProcessTrusted is a read-only, non-prompting system query.
    unsafe { AXIsProcessTrusted() != 0 }
}

#[derive(Debug, Default)]
enum FocusRead {
    #[default]
    Unknown,
    Missing,
    Found(Focus),
}

fn focused_field(pid: i32) -> Result<Option<Owned>, &'static str> {
    if pid <= 0 || pid as u32 == std::process::id() || !trusted() {
        return Err("selectionUnavailable");
    }
    // SAFETY: Create returns a retained proxy for the supplied process.
    let app = Owned::from_create_rule(unsafe { AXUIElementCreateApplication(pid) })
        .and_then(Owned::element)
        .ok_or("selectionUnavailable")?;
    match app.copy_attribute("AXFocusedUIElement") {
        Ok(field) => field.element().map(Some).ok_or("selectionUnavailable"),
        Err(code) if may_copy_on_error(code, trusted()) => Ok(None),
        Err(_) => Err("selectionUnavailable"),
    }
}

impl Focus {
    fn read(pid: i32) -> FocusRead {
        let field = match focused_field(pid) {
            Ok(Some(field)) => field,
            Ok(None) => return FocusRead::Missing,
            Err(_) => return FocusRead::Unknown,
        };
        let Some(window) = field.attribute("AXWindow").and_then(Owned::element) else {
            return FocusRead::Unknown;
        };
        FocusRead::Found(Self { window, field })
    }

    fn changed(&self, current: &Self) -> Option<bool> {
        self.field.valid()?;
        self.window.valid()?;
        // SAFETY: the owned references on both sides live through the comparison.
        Some(unsafe {
            CFEqual(self.window.0, current.window.0) == 0
                || CFEqual(self.field.0, current.field.0) == 0
        })
    }
}

#[derive(Clone, Debug, Default)]
pub struct FocusCapture(Arc<Mutex<FocusRead>>);

impl FocusCapture {
    pub fn start(pid: i32) -> Self {
        let capture = Self::default();
        let slot = capture.0.clone();
        // A new recording allocates its own slot; late results cannot cross sessions.
        std::thread::spawn(move || {
            let focus = Focus::read(pid);
            if let Ok(mut guard) = slot.lock() {
                *guard = focus;
            }
        });
        capture
    }

    pub fn changed(&self, pid: i32) -> Option<bool> {
        let guard = self.0.try_lock().ok()?;
        match (&*guard, Focus::read(pid)) {
            (FocusRead::Found(before), FocusRead::Found(after)) => before.changed(&after),
            _ => None,
        }
    }

    /// Both explicitly missing is allowed only for rewrite's verified copy path.
    pub fn rewrite_matches(&self, pid: i32, allow_missing: bool) -> bool {
        let Ok(guard) = self.0.try_lock() else {
            return false;
        };
        match (&*guard, Focus::read(pid)) {
            (FocusRead::Found(before), FocusRead::Found(after)) => {
                before.changed(&after) == Some(false)
            }
            (FocusRead::Missing, FocusRead::Missing) => allow_missing,
            _ => false,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Range {
    location: isize,
    length: isize,
}

impl Owned {
    fn string(&self) -> Option<String> {
        // SAFETY: CFString is toll-free bridged to NSString. Check the type
        // before borrowing and copy before releasing the owned CF reference.
        unsafe {
            if CFGetTypeID(self.0) != CFStringGetTypeID() {
                return None;
            }
            Some((&*self.0.cast::<NSString>()).to_string())
        }
    }

    fn range(&self) -> Option<Range> {
        let mut range = Range::default();
        // SAFETY: type 4 is kAXValueCFRangeType. AXValueGetValue writes only
        // on a matching type into a correctly aligned repr(C) CFRange.
        unsafe {
            (CFGetTypeID(self.0) == AXValueGetTypeID()
                && AXValueGetValue(self.0, 4, &mut range) != 0
                && range.location >= 0
                && range.length >= 0)
                .then_some(range)
        }
    }

    fn password(&self) -> Result<bool, &'static str> {
        match self.copy_attribute("AXSubrole") {
            Ok(value) => Ok(value.string().ok_or("selectionUnavailable")? == "AXSecureTextField"),
            Err(-25205 | -25212) => Ok(false), // unsupported or no subrole
            Err(_) => Err("selectionUnavailable"),
        }
    }
}

use crate::rewrite::{Captured, Selection, Source};

/// Missing permissions, invalid elements and timeouts never trigger Cmd+C.
pub fn selection(pid: i32) -> Captured {
    if crate::secure_input::is_enabled_now() {
        return Err("protected");
    }
    let Some(field) = focused_field(pid)? else {
        return Ok(Source::Copy(None));
    };
    if field.password()? || crate::secure_input::is_enabled_now() {
        return Err("protected");
    }
    let range = match field.copy_attribute("AXSelectedTextRange") {
        Ok(value) => {
            let range = value.range().ok_or("selectionUnavailable")?;
            if range.length == 0 {
                return Err("emptySelection");
            }
            Some((range.location, range.length))
        }
        Err(code) if may_copy_on_error(code, trusted()) => None,
        Err(_) => return Err("selectionUnavailable"),
    };
    match field.copy_attribute("AXSelectedText") {
        Ok(value) => {
            Selection::new(value.string().ok_or("selectionUnavailable")?, range).map(Source::Ax)
        }
        Err(code) if may_copy_on_error(code, trusted()) => Ok(Source::Copy(range)),
        Err(_) => Err("selectionUnavailable"),
    }
}

/// Metadata and a retained field, never the full field contents. AX offsets
/// count UTF-16 code units, not Unicode scalars or bytes.
pub struct Insertion {
    focus: Focus,
    pid: i32,
    start: isize,
    total: isize,
}

impl Owned {
    fn count(&self) -> Option<isize> {
        let number = self.attribute("AXNumberOfCharacters")?;
        let mut n = 0isize;
        // SAFETY: CFNumber type checked; kCFNumberCFIndexType (14) writes
        // to an aligned pointer-sized signed integer.
        unsafe {
            (CFGetTypeID(number.0) == CFNumberGetTypeID()
                && CFNumberGetValue(number.0, 14, (&mut n as *mut isize).cast()) != 0
                && n >= 0)
                .then_some(n)
        }
    }

    fn text_range(&self, range: Range) -> Option<String> {
        let key = NSString::from_str("AXStringForRange");
        let mut result = std::ptr::null();
        // SAFETY: AXValue copies the repr(C) CFRange (type 4). Both Create
        // and Copy return owned CF objects and all inputs outlive the calls.
        unsafe {
            let param = Owned::from_create_rule(AXValueCreate(4, (&range as *const Range).cast()))?;
            if AXUIElementCopyParameterizedAttributeValue(
                self.0,
                (&*key as *const NSString).cast(),
                param.0,
                &mut result,
            ) != 0
            {
                return None;
            }
            Owned::from_create_rule(result)?.string()
        }
    }

    fn composing(&self) -> Option<bool> {
        match self.copy_attribute("AXMarkedTextRange") {
            Ok(v) => Some(v.range()?.length > 0),
            Err(-25205 | -25212) => Some(false),
            _ => None,
        }
    }
}

pub enum Observation {
    Editing,
    Text(String),
}

impl Insertion {
    pub fn before(pid: i32) -> Option<Self> {
        if crate::secure_input::is_enabled_now() || crate::focus_target::frontmost_app()?.pid != pid
        {
            return None;
        }
        let FocusRead::Found(focus) = Focus::read(pid) else {
            return None;
        };
        if focus.field.password().ok()? || focus.field.composing()? {
            return None;
        }
        let caret = focus.field.attribute("AXSelectedTextRange")?.range()?;
        let total = focus.field.count()?;
        if caret.length != 0 || caret.location > total {
            return None;
        }
        Some(Self {
            focus,
            pid,
            start: caret.location,
            total,
        })
    }

    pub fn observe(
        &self,
        expected: isize,
        initial: bool,
        active: impl Fn() -> bool,
    ) -> Option<Observation> {
        if crate::secure_input::is_enabled_now()
            || crate::focus_target::frontmost_app()?.pid != self.pid
        {
            return None;
        }
        let FocusRead::Found(current) = Focus::read(self.pid) else {
            return None;
        };
        if self.focus.changed(&current)? || current.field.password().ok()? {
            return None;
        }
        let field = &current.field;
        let caret = field.attribute("AXSelectedTextRange")?.range()?;
        let count = field.count()?;
        let length = count.checked_sub(self.total)?;
        let end = self.start.checked_add(length)?;
        if length <= 0
            || (length - expected).abs() > 16
            || caret.location < self.start
            || caret.location > end
            || end > count
        {
            return None;
        }
        if caret.location.checked_add(caret.length)? > end {
            return None;
        }
        if caret.length != 0 || field.composing()? {
            return Some(Observation::Editing);
        }
        if initial && (length != expected || caret.location != end) {
            return None;
        }
        // Only the inserted span, with its bounded net change in length.
        if !active() || crate::secure_input::is_enabled_now() {
            return None;
        }
        let text = field.text_range(Range {
            location: self.start,
            length,
        })?;
        if text.encode_utf16().count() != length as usize
            || field.count()? != count
            || crate::secure_input::is_enabled_now()
        {
            return None;
        }
        Some(Observation::Text(text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_explicit_missing_or_unsupported_allows_copy() {
        for status in [-25205, -25212] {
            assert!(may_copy_on_error(status, true));
            assert!(!may_copy_on_error(status, false));
        }
        for status in [-25204, -25202, -25211, -25200] {
            assert!(!may_copy_on_error(status, true));
        }
    }
}
