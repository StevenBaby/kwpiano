//! Linux log helpers: timestamp, stderr echo and plug-in stdio capture.

use std::sync::atomic::{AtomicI32, Ordering};

pub fn local_stamp() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| format!("unix {}.{:03}", d.as_secs(), d.subsec_millis()))
        .unwrap_or_else(|_| "unknown".to_string())
}

pub fn stderr_usable() -> bool {
    true
}

/// Saved original stderr fd (before plug-in stdio capture); -1 = not captured.
static SAVED_STDERR: AtomicI32 = AtomicI32::new(-1);

/// Echo a log line to the real terminal stderr: after `capture_plugin_stdio`
/// fd 2 is a pipe, so write to the saved fd instead of looping the line back
/// into the plug-in buffer.
pub fn write_stderr(line: &str) {
    let fd = SAVED_STDERR.load(Ordering::Relaxed);
    if fd >= 0 {
        let out = format!("{line}\n");
        unsafe {
            libc::write(fd, out.as_ptr() as *const _, out.len());
        }
    } else {
        eprintln!("{line}");
    }
}

/// Redirect this process's stdout/stderr into a pipe and copy every line into
/// the plug-in log buffer (also echoed to the original stderr so the terminal
/// keeps showing it).
pub fn capture_plugin_stdio(mut push: impl FnMut(&str) + Send + 'static) {
    use std::io::BufRead;
    use std::os::unix::io::FromRawFd;

    let mut fds = [0i32; 2];
    if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
        return;
    }
    let saved = unsafe { libc::dup(2) };
    if saved < 0 {
        unsafe {
            libc::close(fds[0]);
            libc::close(fds[1]);
        }
        return;
    }
    SAVED_STDERR.store(saved, Ordering::Relaxed);
    unsafe {
        libc::dup2(fds[1], 1);
        libc::dup2(fds[1], 2);
        libc::close(fds[1]);
    }
    let read_fd = fds[0];
    let _ = std::thread::Builder::new()
        .name("kwpiano-plugin-stdio".to_string())
        .spawn(move || {
            let file = unsafe { std::fs::File::from_raw_fd(read_fd) };
            let mut reader = std::io::BufReader::new(file);
            let mut buf = Vec::new();
            loop {
                buf.clear();
                match reader.read_until(b'\n', &mut buf) {
                    Ok(0) => break,
                    Ok(_) => {
                        let text = String::from_utf8_lossy(&buf);
                        let line = text.trim_end_matches(['\r', '\n']);
                        if line.is_empty() {
                            continue;
                        }
                        push(line);
                        // echo to the real terminal stderr (fd 2 is the pipe now)
                        let out = format!("{line}\n");
                        unsafe {
                            libc::write(saved, out.as_ptr() as *const _, out.len());
                        }
                    }
                    Err(_) => break,
                }
            }
        });
}
