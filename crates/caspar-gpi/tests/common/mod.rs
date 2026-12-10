//! Shared by the pty tests: a raw, non-blocking pseudo-terminal whose slave
//! the device opens as a real serial port.

use std::ffi::CStr;
use std::fs::File;
use std::os::fd::{FromRawFd, OwnedFd};
use std::sync::Arc;

/// A raw, non-blocking pty: the master end for the box, the slave's path for
/// the device.
pub fn open_pty() -> (Arc<File>, String) {
    let mut master = -1;
    let mut slave = -1;
    let mut name = [0 as libc::c_char; 256];
    // SAFETY: openpty writes two fds and at most 256 bytes of name (the
    // size glibc documents for it) into locals that outlive the call; the
    // termios and window size pointers may be null.
    let rc = unsafe {
        libc::openpty(
            &mut master,
            &mut slave,
            name.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    assert_eq!(rc, 0, "openpty");
    // SAFETY: openpty succeeded, so both fds are open and ours; each is
    // owned by one OwnedFd from here and closed once, on drop.
    let (master, slave) = unsafe { (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave)) };
    let master = File::from(master);
    let fd = std::os::fd::AsRawFd::as_raw_fd(&master);
    // SAFETY: `fd` is open for as long as `master` lives (all of this
    // block); termios is plain data for which zeroes are valid, and
    // tcgetattr fills it before it is read.
    unsafe {
        let mut t: libc::termios = std::mem::zeroed();
        assert_eq!(libc::tcgetattr(fd, &mut t), 0, "tcgetattr");
        libc::cfmakeraw(&mut t);
        assert_eq!(libc::tcsetattr(fd, libc::TCSANOW, &t), 0, "tcsetattr");
        let flags = libc::fcntl(fd, libc::F_GETFL);
        assert_eq!(libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK), 0);
    }
    // The device opens the slave by path; this copy is not needed.
    drop(slave);
    // SAFETY: openpty wrote a NUL-terminated path into `name`.
    let name = unsafe { CStr::from_ptr(name.as_ptr()) }
        .to_string_lossy()
        .into_owned();
    (Arc::new(master), name)
}
