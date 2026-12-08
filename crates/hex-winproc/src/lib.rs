//! Keeps a detached child from holding the caller's pipes open on Windows.
//!
//! `CreateProcess` runs with handle inheritance on, so a daemon spawned from a
//! process whose standard handles are inheritable pipe ends keeps those pipes
//! open: a caller reading `hex gate start`'s output never sees end of file
//! until the daemon exits. Std has no stable way to switch the inheritance off
//! per spawn, so this crate clears the flag on the handles themselves.

/// Clears `HANDLE_FLAG_INHERIT` on this process's standard input, output and
/// error, so a child spawned afterwards inherits none of them. A child that
/// asks for an inherited stream still gets one: std duplicates the handle as
/// inheritable for that spawn.
///
/// # Errors
/// The OS error of the first handle whose flag could not be cleared. A
/// missing standard handle (a GUI process has none) is not an error.
#[cfg(windows)]
pub fn keep_std_handles_from_children() -> std::io::Result<()> {
    use std::os::windows::io::AsRawHandle;

    let handles = [
        std::io::stdin().as_raw_handle(),
        std::io::stdout().as_raw_handle(),
        std::io::stderr().as_raw_handle(),
    ];
    // A process without a console has null or `INVALID_HANDLE_VALUE` standard handles.
    let present =
        |handle: &std::os::windows::io::RawHandle| ![0, usize::MAX].contains(&handle.addr());
    for handle in handles.into_iter().filter(present) {
        #[expect(
            unsafe_code,
            reason = "SetHandleInformation has no safe wrapper in std"
        )]
        // SAFETY: `handle` is this process's live standard handle, owned by std for the
        // process lifetime; the call changes only its inheritance flag, never closes it.
        let done = unsafe {
            windows_sys::Win32::Foundation::SetHandleInformation(
                handle.cast(),
                windows_sys::Win32::Foundation::HANDLE_FLAG_INHERIT,
                0,
            )
        };
        if done == 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}

#[cfg(all(test, windows))]
mod tests {
    use std::os::windows::io::AsRawHandle;

    #[test]
    fn the_standard_handles_are_no_longer_inheritable() {
        super::keep_std_handles_from_children().expect("the flags clear");
        let mut flags = 0;
        let handle = std::io::stdout().as_raw_handle();
        if handle.is_null() {
            return;
        }
        #[expect(
            unsafe_code,
            reason = "GetHandleInformation has no safe wrapper in std"
        )]
        // SAFETY: the live stdout handle of this process; the call only reads its flags.
        let read = unsafe {
            windows_sys::Win32::Foundation::GetHandleInformation(handle.cast(), &raw mut flags)
        };
        assert_ne!(read, 0, "{}", std::io::Error::last_os_error());
        assert_eq!(
            flags & windows_sys::Win32::Foundation::HANDLE_FLAG_INHERIT,
            0
        );
    }
}
