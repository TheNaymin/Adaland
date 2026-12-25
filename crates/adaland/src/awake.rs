//! Keeps the screen and the PC awake. Windows drops the request when the process
//! ends, so a crash cannot leave it behind.

use windows::Win32::System::Power::*;

/// The request belongs to the thread that makes it: call this only from the UI thread.
/// Returns whether Windows took it.
pub fn set(on: bool) -> bool {
    let wish = if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED } else { ES_CONTINUOUS };
    // Zero means failure. Else it is the state before.
    unsafe { SetThreadExecutionState(wish) }.0 != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_and_lets_go() {
        let state = || unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
        assert!(set(true));
        assert!(state().contains(ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED));
        assert!(set(true) && set(false));
        assert!(!state().contains(ES_DISPLAY_REQUIRED));
    }
}
