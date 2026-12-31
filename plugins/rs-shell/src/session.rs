//! The Windows session this shell serves, and a note of its troubles that another account can read.
use crate::{log, wide};
use std::ptr;
use windows_sys::Win32::System::{EventLog::{DeregisterEventSource, EVENTLOG_WARNING_TYPE, RegisterEventSourceW, ReportEventW}, RemoteDesktop::*};

/// False while another account is on the screen ("Switch user"): this one goes on in the background. A locked screen counts as on.
pub(crate) fn on_screen() -> bool {
    unsafe {
        let (mut buf, mut len) = (ptr::null_mut(), 0);
        if WTSQuerySessionInformationW(WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTSConnectState, &mut buf, &mut len) == 0 || buf.is_null() {
            return true;
        }
        let state = if len as usize >= size_of::<i32>() { *buf.cast::<i32>() } else { WTSActive };
        WTSFreeMemory(buf.cast());
        state == WTSActive
    }
}

/// Into this account's log.txt, and into the Application event log (source "YRust"): the log.txt of another account is closed
/// to everybody else, administrators' normal programs too.
pub(crate) fn report(msg: &str) {
    log(msg);
    unsafe {
        let h = RegisterEventSourceW(ptr::null(), wide("YRust").as_ptr());
        if h.is_null() { return; }
        let text = wide(msg);
        let strings = [text.as_ptr()];
        ReportEventW(h, EVENTLOG_WARNING_TYPE, 0, 1, ptr::null_mut(), 1, 0, strings.as_ptr(), ptr::null());
        DeregisterEventSource(h);
    }
}

#[cfg(test)]
#[test]
fn the_session_can_be_asked() {
    let _ = on_screen(); // on a build server either answer is right; it must not crash
}
