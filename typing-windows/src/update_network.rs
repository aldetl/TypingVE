//! Bounded asynchronous WinHTTP transport. No UI or input state is accessed here.
use super::*;
use std::{ffi::c_void, sync::mpsc, time::Instant};
use typing_host::updates::{FEED_URL, RESPONSE_LIMIT, TIMEOUT_SECONDS};
use windows_sys::Win32::Networking::WinHttp::*;

enum Event {
    Sent,
    Headers,
    Data(Vec<u8>),
    Error(u32),
}
struct Context {
    events: mpsc::Sender<Event>,
    // The allocation stays stable until HANDLE_CLOSING, including cancellation.
    // Rust never reads it; READ_COMPLETE supplies the completed native buffer.
    buffer: Mutex<Box<[u8; 4096]>>,
}
struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn handle(value: *mut c_void) -> Result<Handle, Message> {
    if value.is_null() {
        Err(network_error(unsafe { GetLastError() }))
    } else {
        Ok(Handle(value))
    }
}
fn network_error(code: u32) -> Message {
    msg!(
        "updates.network",
        "The network request failed (code {code}). Check your connection and try again.",
        code = code
    )
}
unsafe extern "system" fn status(
    _: *mut c_void,
    value: usize,
    code: u32,
    info: *mut c_void,
    length: u32,
) {
    if value == 0 {
        return;
    }
    if code == WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING {
        // This is WinHTTP's final notification. Release its reference only now.
        drop(unsafe { Arc::from_raw(value as *const Context) });
        return;
    }
    let context = unsafe { &*(value as *const Context) };
    let event = match code {
        WINHTTP_CALLBACK_STATUS_SENDREQUEST_COMPLETE => Event::Sent,
        WINHTTP_CALLBACK_STATUS_HEADERS_AVAILABLE => Event::Headers,
        WINHTTP_CALLBACK_STATUS_READ_COMPLETE => Event::Data(if length == 0 {
            Vec::new()
        } else {
            unsafe { std::slice::from_raw_parts(info.cast::<u8>(), length as usize) }.to_vec()
        }),
        WINHTTP_CALLBACK_STATUS_REQUEST_ERROR if !info.is_null() => {
            Event::Error(unsafe { (*(info as *const WINHTTP_ASYNC_RESULT)).dwError })
        }
        _ => return,
    };
    let _ = context.events.send(event);
}
fn checked(result: BOOL) -> Result<(), Message> {
    if result != 0 {
        Ok(())
    } else {
        Err(network_error(unsafe { GetLastError() }))
    }
}
fn wait(
    events: &mpsc::Receiver<Event>,
    start: Instant,
    cancelled: &AtomicBool,
) -> Result<Event, Message> {
    loop {
        if cancelled.load(Ordering::SeqCst) {
            return Err(msg!("updates.cancelled", "Update check cancelled."));
        }
        let remaining = Duration::from_secs_f64(TIMEOUT_SECONDS)
            .checked_sub(start.elapsed())
            .ok_or_else(|| {
                msg!(
                    "updates.timeout",
                    "The update check timed out after 10 seconds."
                )
            })?;
        match events.recv_timeout(remaining.min(Duration::from_millis(50))) {
            Ok(Event::Error(code)) => return Err(network_error(code)),
            Ok(event) => return Ok(event),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => return Err(network_error(ERROR_OPERATION_ABORTED)),
        }
    }
}

pub fn fetch(cancelled: &AtomicBool, os: [u32; 3]) -> Result<Vec<u8>, Message> {
    let start = Instant::now();
    let (host, path) = FEED_URL
        .strip_prefix("https://")
        .and_then(|url| url.split_once('/'))
        .ok_or_else(|| network_error(ERROR_INVALID_DATA))?;
    // Automatic proxy selection is supported from Windows 8.1. Windows 7 uses
    // the system WinHTTP proxy configuration without importing newer APIs.
    let proxy = if os >= [6, 3, 0] {
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY
    } else {
        WINHTTP_ACCESS_TYPE_DEFAULT_PROXY
    };
    let session = handle(unsafe {
        WinHttpOpen(
            wide("TypingVE Update Check").as_ptr(),
            proxy,
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_ASYNC,
        )
    })?;
    let timeout_ms = (TIMEOUT_SECONDS * 1000.) as i32;
    checked(unsafe {
        WinHttpSetTimeouts(session.0, timeout_ms, timeout_ms, timeout_ms, timeout_ms)
    })?;
    let connection = handle(unsafe { WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0) })?;
    let accept = wide("application/json");
    let types = [accept.as_ptr(), std::ptr::null()];
    let request = handle(unsafe {
        WinHttpOpenRequest(
            connection.0,
            wide("GET").as_ptr(),
            wide(&format!("/{path}")).as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            types.as_ptr(),
            WINHTTP_FLAG_SECURE,
        )
    })?;
    let disabled =
        WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_AUTHENTICATION;
    checked(unsafe {
        WinHttpSetOption(
            request.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&disabled as *const u32).cast(),
            4,
        )
    })?;
    let (sender, receiver) = mpsc::channel();
    let context = Arc::new(Context {
        events: sender,
        buffer: Mutex::new(Box::new([0; 4096])),
    });
    let previous = unsafe {
        WinHttpSetStatusCallback(
            request.0,
            Some(status),
            WINHTTP_CALLBACK_FLAG_SENDREQUEST_COMPLETE
                | WINHTTP_CALLBACK_FLAG_HEADERS_AVAILABLE
                | WINHTTP_CALLBACK_FLAG_READ_COMPLETE
                | WINHTTP_CALLBACK_FLAG_REQUEST_ERROR
                | WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING,
            0,
        )
    };
    if previous.is_some_and(|callback| callback as usize == usize::MAX) {
        return Err(network_error(unsafe { GetLastError() }));
    }
    let native_context = Arc::into_raw(context.clone()) as usize;
    if let Err(error) = checked(unsafe {
        WinHttpSetOption(
            request.0,
            WINHTTP_OPTION_CONTEXT_VALUE,
            (&native_context as *const usize).cast(),
            std::mem::size_of::<usize>() as u32,
        )
    }) {
        unsafe {
            WinHttpSetStatusCallback(request.0, None, 0, 0);
        }
        drop(unsafe { Arc::from_raw(native_context as *const Context) });
        return Err(error);
    }
    // No cookie/auth headers, credentials, app version or user data are sent.
    let headers =
        wide("Accept: application/json\r\nCache-Control: no-cache\r\nPragma: no-cache\r\n");
    checked(unsafe {
        WinHttpSendRequest(
            request.0,
            headers.as_ptr(),
            (headers.len() - 1) as u32,
            std::ptr::null(),
            0,
            0,
            native_context,
        )
    })?;
    if !matches!(wait(&receiver, start, cancelled)?, Event::Sent) {
        return Err(network_error(ERROR_INVALID_DATA));
    }
    checked(unsafe { WinHttpReceiveResponse(request.0, std::ptr::null_mut()) })?;
    if !matches!(wait(&receiver, start, cancelled)?, Event::Headers) {
        return Err(network_error(ERROR_INVALID_DATA));
    }
    let mut response = 0u32;
    let mut size = 4;
    checked(unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            (&mut response as *mut u32).cast(),
            &mut size,
            std::ptr::null_mut(),
        )
    })?;
    if response != 200 {
        return Err(msg!(
            "updates.http",
            "The update server returned HTTP {code}.",
            code = response
        ));
    }
    let mut bytes = Vec::new();
    loop {
        let buffer = context.buffer.lock().unwrap().as_mut_ptr();
        checked(unsafe { WinHttpReadData(request.0, buffer.cast(), 4096, std::ptr::null_mut()) })?;
        let Event::Data(data) = wait(&receiver, start, cancelled)? else {
            return Err(network_error(ERROR_INVALID_DATA));
        };
        if data.is_empty() {
            return Ok(bytes);
        }
        if data.len() > RESPONSE_LIMIT.saturating_sub(bytes.len()) {
            return Err(msg!(
                "updates.oversized",
                "The release feed exceeds the 64 KiB limit."
            ));
        }
        bytes.extend(data);
    }
    // Closing the async request cancels pending I/O; its callback-owned Arc
    // keeps the buffer alive until HANDLE_CLOSING, after this worker returns.
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deadline_and_cancellation_do_not_wait_for_native_completion() {
        let (_sender, receiver) = mpsc::channel();
        assert!(
            wait(
                &receiver,
                Instant::now() - Duration::from_secs(11),
                &AtomicBool::new(false)
            )
            .is_err()
        );
        assert!(wait(&receiver, Instant::now(), &AtomicBool::new(true)).is_err());
    }
    #[test]
    fn callback_buffer_lives_until_final_handle_notification() {
        let (sender, receiver) = mpsc::channel();
        let context = Arc::new(Context {
            events: sender,
            buffer: Mutex::new(Box::new([0; 4096])),
        });
        let native = Arc::into_raw(context.clone()) as usize;
        let mut data = [1u8, 2, 3];
        unsafe {
            status(
                std::ptr::null_mut(),
                native,
                WINHTTP_CALLBACK_STATUS_READ_COMPLETE,
                data.as_mut_ptr().cast(),
                3,
            );
        }
        assert!(matches!(receiver.try_recv(),Ok(Event::Data(bytes)) if bytes==[1,2,3]));
        assert_eq!(Arc::strong_count(&context), 2);
        unsafe {
            status(
                std::ptr::null_mut(),
                native,
                WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING,
                std::ptr::null_mut(),
                0,
            );
        }
        assert_eq!(Arc::strong_count(&context), 1);
    }
}
