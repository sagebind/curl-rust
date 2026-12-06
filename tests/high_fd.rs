//! Transfers must work when libcurl's sockets get file descriptor numbers at
//! or above `FD_SETSIZE`.
//!
//! A libcurl that waits with `select()` cannot watch such descriptors, which
//! is why the bundled libcurl is built to wait with `poll()` on these targets.
#![cfg(all(unix, not(target_vendor = "apple")))]

use std::fs::File;
use std::os::unix::io::AsRawFd;
use std::time::Duration;

macro_rules! t {
    ($e:expr) => {
        match $e {
            Ok(e) => e,
            Err(e) => panic!("{} failed with {:?}", stringify!($e), e),
        }
    };
}

use curl::easy::Easy;

use crate::server::Server;
mod server;

/// Raises the soft limit on open files to at least `wanted`.
///
/// Returns `false` when the hard limit doesn't allow it.
fn raise_open_file_limit(wanted: libc::rlim_t) -> bool {
    unsafe {
        let mut limit: libc::rlimit = std::mem::zeroed();
        if libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) != 0 {
            return false;
        }
        if limit.rlim_cur >= wanted {
            return true;
        }
        if limit.rlim_max < wanted {
            return false;
        }
        limit.rlim_cur = wanted;
        libc::setrlimit(libc::RLIMIT_NOFILE, &limit) == 0
    }
}

#[test]
fn transfer_on_descriptors_above_fd_setsize() {
    let fd_setsize = libc::FD_SETSIZE as usize;
    if !raise_open_file_limit((fd_setsize + 64) as libc::rlim_t) {
        println!("skipped: the open file limit cannot be raised above FD_SETSIZE");
        return;
    }

    let s = Server::new();
    s.receive(
        "\
         GET / HTTP/1.1\r\n\
         Host: 127.0.0.1:$PORT\r\n\
         Accept: */*\r\n\
         \r\n",
    );
    s.send("HTTP/1.1 200 OK\r\n\r\n");

    // Take every descriptor number below `FD_SETSIZE`, so that the ones
    // libcurl opens for the transfer are all at or above it.
    let mut held = Vec::new();
    loop {
        let file = t!(File::open("/dev/null"));
        let fd = file.as_raw_fd() as usize;
        held.push(file);
        if fd >= fd_setsize {
            break;
        }
    }

    let mut handle = Easy::new();
    t!(handle.timeout(Duration::new(20, 0)));
    t!(handle.url(&s.url("/")));
    t!(handle.perform());
}
