//! Minimal client/render ABI. All pointers returned by wait_event are borrowed until its next call.
use std::ffi::{c_char, c_int, c_void};
pub type Handle = c_void;
pub type RenderContext = c_void;
#[repr(C)]
pub struct Event {
    pub id: c_int,
    pub error: c_int,
    pub userdata: u64,
    pub data: *mut c_void,
}
#[repr(C)]
pub struct Property {
    pub name: *const c_char,
    pub format: c_int,
    pub data: *mut c_void,
}
/// MPV_EVENT_LOG_MESSAGE (2), client.h mpv_event_log_message.
/// All three strings are borrowed until the next mpv_wait_event call.
#[repr(C)]
pub struct LogMessage {
    pub prefix: *const c_char,
    pub level: *const c_char,
    pub text: *const c_char,
    pub log_level: c_int,
}
#[repr(C)]
pub struct EndFile {
    pub reason: c_int,
    pub error: c_int,
    pub playlist_entry_id: i64,
    pub playlist_insert_id: i64,
    pub playlist_insert_num_entries: c_int,
}
/// render.h mpv_render_frame_info (MPV_RENDER_PARAM_NEXT_FRAME_INFO = 11).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RenderFrameInfo {
    pub flags: u64,
    pub target_time: i64,
}
impl RenderFrameInfo {
    /// MPV_RENDER_FRAME_INFO_PRESENT: a frame is ready to render.
    pub const PRESENT: u64 = 1 << 0;
}
pub const RENDER_PARAM_NEXT_FRAME_INFO: c_int = 11;
pub const RENDER_PARAM_BLOCK_FOR_TARGET_TIME: c_int = 12;

#[repr(C)]
pub struct Param {
    pub kind: c_int,
    pub data: *mut c_void,
}
impl Param {
    pub fn new(kind: c_int, data: *mut c_void) -> Self {
        Self { kind, data }
    }
    pub fn end() -> Self {
        Self::new(0, std::ptr::null_mut())
    }
}
// mpv_node / mpv_node_list from client.h. Union members are read only after
// checking the format discriminant. Lists and strings remain event-owned.
#[repr(C)]
pub union NodeValue {
    pub string: *const c_char,
    pub flag: c_int,
    pub int64: i64,
    pub double: f64,
    pub list: *const NodeList,
}
#[repr(C)]
pub struct Node {
    pub value: NodeValue,
    pub format: c_int,
}
#[repr(C)]
pub struct NodeList {
    pub num: c_int,
    pub values: *const Node,
    pub keys: *const *const c_char,
}
pub type Callback = unsafe extern "C" fn(*mut c_void);
pub type RequestLogMessages = unsafe extern "C" fn(*mut Handle, *const c_char) -> c_int;

/// Best effort only.
///
/// # Safety
/// The handle must belong to the supplied native API and remain valid for the call.
pub unsafe fn enable_warning_capture(
    request: Option<RequestLogMessages>,
    handle: *mut Handle,
) -> bool {
    request.is_some_and(|request| unsafe { request(handle, c"warn".as_ptr()) >= 0 })
}

pub struct Api {
    pub get_property_string: unsafe extern "C" fn(*mut Handle, *const c_char) -> *mut c_char,
    pub free: unsafe extern "C" fn(*mut c_void),
    pub create: unsafe extern "C" fn() -> *mut Handle,
    pub initialize: unsafe extern "C" fn(*mut Handle) -> c_int,
    // Best-effort diagnostics must not turn a missing optional symbol into a
    // playback capability failure.
    pub request_log_messages: Option<RequestLogMessages>,
    pub terminate: unsafe extern "C" fn(*mut Handle),
    pub error_string: unsafe extern "C" fn(c_int) -> *const c_char,
    pub option: unsafe extern "C" fn(*mut Handle, *const c_char, *const c_char) -> c_int,
    pub observe: unsafe extern "C" fn(*mut Handle, u64, *const c_char, c_int) -> c_int,
    pub command: unsafe extern "C" fn(*mut Handle, u64, *const *const c_char) -> c_int,
    pub wait: unsafe extern "C" fn(*mut Handle, f64) -> *mut Event,
    pub render_create:
        unsafe extern "C" fn(*mut *mut RenderContext, *mut Handle, *mut Param) -> c_int,
    pub render_callback: unsafe extern "C" fn(*mut RenderContext, Option<Callback>, *mut c_void),
    pub render_update: unsafe extern "C" fn(*mut RenderContext) -> u64,
    pub render: unsafe extern "C" fn(*mut RenderContext, *mut Param) -> c_int,
    pub render_get_info: unsafe extern "C" fn(*mut RenderContext, Param) -> c_int,
    pub render_free: unsafe extern "C" fn(*mut RenderContext),
    /// mpv's monotonic clock in microseconds: the unit of
    /// `RenderFrameInfo::target_time` before client API 2.2 (mpv 0.37).
    pub get_time_us: unsafe extern "C" fn(*mut Handle) -> i64,
    /// The same clock in nanoseconds (client API 2.2+). mpv 0.37 also moved its
    /// timers to nanoseconds, and render.c reports `target_time = frame->pts`
    /// unconverted, so with this symbol `target_time` is in nanoseconds even
    /// though render.h still documents microseconds.
    pub get_time_ns: Option<unsafe extern "C" fn(*mut Handle) -> i64>,
}
