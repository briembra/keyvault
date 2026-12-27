//! One JSON line in, one JSON line out, over a local Windows named pipe.

use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::FromRawHandle;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use windows_sys::Win32::Foundation::{
    GetLastError, LocalFree, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
    PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};

use crate::{Request, Response};

const MAX_MESSAGE: u64 = 1024 * 1024;
const MAX_AT_ONCE: usize = 16;
const ERROR_PIPE_BUSY: i32 = 231;

pub fn default_name() -> String {
    let user = std::env::var("USERNAME").unwrap_or_else(|_| "user".into());
    format!(r"\\.\pipe\kluisje-{user}")
}

/// The app's pipe, unless a test names another one.
pub fn client_name() -> String {
    std::env::var("KLUISJE_PIPE").unwrap_or_else(|_| default_name())
}

fn create_instance(name: &str, first: bool) -> io::Result<File> {
    let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    // Full access for the owner (this user) and Windows itself, nobody else.
    let rules: Vec<u16> = "D:P(A;;GA;;;OW)(A;;GA;;;SY)\0".encode_utf16().collect();
    let mut descriptor = std::ptr::null_mut();
    // SAFETY: both strings are NUL terminated and outlive the calls; the
    // descriptor is freed once the pipe has its own copy.
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            rules.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            std::ptr::null_mut(),
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let security = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        let first_flag = if first {
            FILE_FLAG_FIRST_PIPE_INSTANCE
        } else {
            0
        };
        let handle = CreateNamedPipeW(
            wide.as_ptr(),
            PIPE_ACCESS_DUPLEX | first_flag,
            PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            64 * 1024,
            64 * 1024,
            0,
            &security,
        );
        let error = io::Error::last_os_error();
        LocalFree(descriptor);
        if handle == INVALID_HANDLE_VALUE {
            return Err(error);
        }
        Ok(File::from_raw_handle(handle))
    }
}

fn read_line(from: impl Read) -> io::Result<String> {
    let mut line = String::new();
    BufReader::new(from.take(MAX_MESSAGE)).read_line(&mut line)?;
    Ok(line)
}

/// Serves requests in the background. Fails if another copy already does.
pub fn serve<F>(name: &str, answer: F) -> io::Result<()>
where
    F: Fn(Request) -> Response + Send + Sync + 'static,
{
    let name = name.to_string();
    let mut waiting = create_instance(&name, true)?;
    let answer = Arc::new(answer);
    let busy = Arc::new(AtomicUsize::new(0));
    thread::spawn(move || loop {
        use std::os::windows::io::AsRawHandle;
        // SAFETY: the handle belongs to `waiting`, which is alive here.
        let connected = unsafe {
            ConnectNamedPipe(waiting.as_raw_handle(), std::ptr::null_mut()) != 0
                || GetLastError() == ERROR_PIPE_CONNECTED
        };
        let next = loop {
            match create_instance(&name, false) {
                Ok(next) => break next,
                Err(_) => thread::sleep(Duration::from_secs(1)),
            }
        };
        let mut client = std::mem::replace(&mut waiting, next);
        if !connected || busy.load(Ordering::SeqCst) >= MAX_AT_ONCE {
            continue;
        }
        busy.fetch_add(1, Ordering::SeqCst);
        let (answer, busy) = (answer.clone(), busy.clone());
        thread::spawn(move || {
            let response = match read_line(&client)
                .ok()
                .and_then(|line| serde_json::from_str(&line).ok())
            {
                Some(request) => answer(request),
                None => Response::Error {
                    message: "That request could not be read.".into(),
                },
            };
            if let Ok(mut line) = serde_json::to_string(&response) {
                line.push('\n');
                let _ = client.write_all(line.as_bytes());
                // Waits until the other side has read it.
                let _ = client.sync_all();
            }
            busy.fetch_sub(1, Ordering::SeqCst);
        });
    });
    Ok(())
}

/// Sends one request to the running app.
pub fn call(name: &str, request: &Request) -> Result<Response, String> {
    // The server may learn who we are, but may not act as us.
    const SECURITY_IDENTIFICATION: u32 = 0x0001_0000;
    let mut tries = 0;
    let mut pipe = loop {
        match OpenOptions::new()
            .read(true)
            .write(true)
            .security_qos_flags(SECURITY_IDENTIFICATION)
            .open(name)
        {
            Ok(pipe) => break pipe,
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) && tries < 40 => {
                tries += 1;
                thread::sleep(Duration::from_millis(50));
            }
            Err(_) => return Err("Keyvault is not running. Ask the user to open it.".into()),
        }
    };
    let mut line = serde_json::to_string(request).map_err(|e| e.to_string())?;
    line.push('\n');
    let failed = |_| "The connection with Keyvault was lost.".to_string();
    pipe.write_all(line.as_bytes()).map_err(failed)?;
    let mut answer = String::new();
    BufReader::new(pipe)
        .read_line(&mut answer)
        .map_err(failed)?;
    serde_json::from_str(&answer).map_err(|_| "Keyvault sent an unreadable answer.".into())
}
