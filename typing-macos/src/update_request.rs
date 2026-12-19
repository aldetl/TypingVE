//! Bounded native HTTPS transport. Delegate callbacks never reference AppKit controls.
use crate::profile_controls::{Obj, new, send, text};
use block2::Block;
use objc2::{AnyThread, DefinedClass, define_class, rc::Retained, runtime::AnyObject};
use objc2_foundation::{NSData, NSObject, NSObjectProtocol};
use std::sync::Mutex;
use typing_core::{Message, msg};
use typing_host::updates::{FEED_URL, RESPONSE_LIMIT, TIMEOUT_SECONDS};

#[derive(Default)]
struct Transfer {
    bytes: Vec<u8>,
    result: Option<Result<Vec<u8>, Message>>,
}
#[derive(Default)]
pub struct RequestState(Mutex<Transfer>);
define_class!(
    #[unsafe(super(NSObject))]
    #[ivars=RequestState]
    pub struct FeedDelegate;
    unsafe impl NSObjectProtocol for FeedDelegate {}
    impl FeedDelegate {
        #[unsafe(method(URLSession:dataTask:didReceiveResponse:completionHandler:))]
        fn response(&self, _session: &AnyObject, _task: &AnyObject, response: &AnyObject, completion: &Block<dyn Fn(isize)>) {
            let status: isize = send![response, statusCode];
            let length: i64 = send![response, expectedContentLength];
            let error = if status != 200 {
                Some(msg!("updates.http", "The update server returned HTTP {code}.", code = status))
            } else if length > RESPONSE_LIMIT as i64 {
                Some(oversized())
            } else { None };
            let allow = error.is_none();
            if let Some(error) = error { self.fail(error); }
            completion.call((if allow { 1 } else { 0 },));
        }
        #[unsafe(method(URLSession:dataTask:didReceiveData:))]
        fn data(&self, _session: &AnyObject, task: &AnyObject, data: &NSData) {
            let mut transfer = self.ivars().0.lock().unwrap();
            if transfer.result.is_some() { return; }
            if data.len() > RESPONSE_LIMIT.saturating_sub(transfer.bytes.len()) {
                transfer.bytes.clear();
                transfer.result = Some(Err(oversized()));
                drop(transfer);
                let _: () = send![task, cancel];
            } else { transfer.bytes.extend_from_slice(&data.to_vec()); }
        }
        #[unsafe(method(URLSession:task:willPerformHTTPRedirection:newRequest:completionHandler:))]
        fn redirect(&self, _session: &AnyObject, _task: &AnyObject, _response: &AnyObject, _request: &AnyObject, completion: &Block<dyn Fn(*mut AnyObject)>) {
            self.fail(msg!("updates.redirect", "The update server attempted an unsupported redirect."));
            completion.call((std::ptr::null_mut(),));
        }
        #[unsafe(method(URLSession:task:didCompleteWithError:))]
        fn complete(&self, _session: &AnyObject, _task: &AnyObject, error: Option<&AnyObject>) {
            let mut transfer = self.ivars().0.lock().unwrap();
            if transfer.result.is_some() { return; }
            transfer.result = Some(if let Some(error) = error {
                let code: isize = send![error, code];
                Err(msg!("updates.network", "The network request failed (code {code}). Check your connection and try again.", code = code))
            } else { Ok(std::mem::take(&mut transfer.bytes)) });
        }
    }
);
impl FeedDelegate {
    fn fail(&self, error: Message) {
        let mut transfer = self.ivars().0.lock().unwrap();
        if transfer.result.is_none() {
            transfer.bytes.clear();
            transfer.result = Some(Err(error));
        }
    }
}
fn oversized() -> Message {
    msg!(
        "updates.oversized",
        "The release feed exceeds the 64 KiB limit."
    )
}
pub fn timeout() -> Message {
    msg!(
        "updates.timeout",
        "The update check timed out after 10 seconds."
    )
}

pub struct Request {
    session: Obj,
    delegate: Retained<FeedDelegate>,
    started: std::time::Instant,
}
impl Request {
    pub fn start() -> Self {
        let delegate = FeedDelegate::alloc().set_ivars(RequestState::default());
        let delegate: Retained<FeedDelegate> = send![super(delegate), init];
        let config: Obj = send![
            objc2::class!(NSURLSessionConfiguration),
            ephemeralSessionConfiguration
        ];
        let _: () = send![&*config, setTimeoutIntervalForRequest:TIMEOUT_SECONDS];
        let _: () = send![&*config, setTimeoutIntervalForResource:TIMEOUT_SECONDS];
        let _: () = send![&*config, setURLCache:None::<&AnyObject>];
        let _: () = send![&*config, setHTTPShouldSetCookies:false];
        let _: () = send![&*config, setHTTPCookieStorage:None::<&AnyObject>];
        let session: Obj = send![objc2::class!(NSURLSession), sessionWithConfiguration:&*config, delegate:&*delegate, delegateQueue:None::<&AnyObject>];
        let url: Obj = send![objc2::class!(NSURL), URLWithString:&*text(FEED_URL)];
        let request = new("NSMutableURLRequest");
        let _: () = send![&*request, setURL:&*url];
        let _: () = send![&*request, setCachePolicy:1usize];
        let _: () = send![&*request, setTimeoutInterval:TIMEOUT_SECONDS];
        for (key, value) in [
            ("Cache-Control", "no-cache"),
            ("Pragma", "no-cache"),
            ("Accept", "application/json"),
            ("User-Agent", "TypingVE-UpdateCheck"),
        ] {
            let _: () = send![&*request, setValue:&*text(value), forHTTPHeaderField:&*text(key)];
        }
        let task: Obj = send![&*session, dataTaskWithRequest:&*request];
        let started = std::time::Instant::now();
        let _: () = send![&*task, resume];
        Self {
            session,
            delegate,
            started,
        }
    }
    pub fn take_result(&self) -> Option<Result<Vec<u8>, Message>> {
        if self.started.elapsed().as_secs_f64() >= TIMEOUT_SECONDS {
            self.delegate.fail(timeout());
        }
        self.delegate.ivars().0.lock().unwrap().result.take()
    }
}
impl Drop for Request {
    fn drop(&mut self) {
        // The session retains its delegate until invalidation completes. Late callbacks
        // own only transport state, never the result window or a later request.
        let _: () = send![&*self.session, invalidateAndCancel];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use block2::RcBlock;
    use std::cell::Cell;

    #[derive(Default)]
    struct TaskState(Cell<bool>);
    define_class!(
        #[unsafe(super(NSObject))] #[ivars=TaskState]
        struct FixtureTask;
        unsafe impl NSObjectProtocol for FixtureTask {}
        impl FixtureTask {
            #[unsafe(method(cancel))] fn cancel(&self) { self.ivars().0.set(true); }
            #[unsafe(method(invalidateAndCancel))] fn invalidate(&self) { self.ivars().0.set(true); }
        }
    );
    define_class!(
        #[unsafe(super(NSObject))] #[ivars=(isize,i64)]
        struct FixtureResponse;
        unsafe impl NSObjectProtocol for FixtureResponse {}
        impl FixtureResponse {
            #[unsafe(method(statusCode))] fn status(&self)->isize { self.ivars().0 }
            #[unsafe(method(expectedContentLength))] fn length(&self)->i64 { self.ivars().1 }
        }
    );
    fn delegate() -> Retained<FeedDelegate> {
        let d = FeedDelegate::alloc().set_ivars(RequestState::default());
        send![super(d), init]
    }
    fn task() -> Retained<FixtureTask> {
        let t = FixtureTask::alloc().set_ivars(TaskState::default());
        send![super(t), init]
    }
    #[test]
    fn native_delegate_caps_streamed_and_declared_responses() {
        for (status, length, allow) in [
            (200, -1, 1),
            (200, RESPONSE_LIMIT as i64, 1),
            (200, RESPONSE_LIMIT as i64 + 1, 0),
            (404, 0, 0),
        ] {
            let d = delegate();
            let t = task();
            let r = FixtureResponse::alloc().set_ivars((status, length));
            let r: Retained<FixtureResponse> = send![super(r), init];
            let disposition = Cell::new(-1isize);
            let completion = RcBlock::new(|v| disposition.set(v));
            let _: () = send![&*d,URLSession:&*t,dataTask:&*t,didReceiveResponse:&*r,completionHandler:&*completion];
            assert_eq!(disposition.get(), allow);
        }
        let d = delegate();
        let t = task();
        for _ in 0..2 {
            let data = NSData::with_bytes(&vec![b' '; RESPONSE_LIMIT / 2]);
            let _: () = send![&*d,URLSession:&*t,dataTask:&*t,didReceiveData:&*data];
        }
        assert_eq!(d.ivars().0.lock().unwrap().bytes.len(), RESPONSE_LIMIT);
        let data = NSData::with_bytes(b"x");
        let _: () = send![&*d,URLSession:&*t,dataTask:&*t,didReceiveData:&*data];
        assert!(t.ivars().0.get());
        let _: () = send![&*d,URLSession:&*t,task:&*t,didCompleteWithError:None::<&AnyObject>];
        assert!(
            d.ivars()
                .0
                .lock()
                .unwrap()
                .result
                .as_ref()
                .unwrap()
                .is_err()
        );
    }
    #[test]
    fn redirect_deadline_and_late_completion_cannot_create_success() {
        let d = delegate();
        let t = task();
        let called = Cell::new(false);
        let completion = RcBlock::new(|request: *mut AnyObject| {
            assert!(request.is_null());
            called.set(true);
        });
        let _: () = send![&*d,URLSession:&*t,task:&*t,willPerformHTTPRedirection:&*t,newRequest:&*t,completionHandler:&*completion];
        assert!(called.get());
        // SAFETY: Erasing the concrete NSObject subclass preserves its ownership.
        let session: Obj = unsafe { Retained::cast_unchecked(t.clone()) };
        let d = delegate();
        let request = Request {
            session,
            delegate: d.clone(),
            started: std::time::Instant::now() - std::time::Duration::from_secs(11),
        };
        assert!(request.take_result().unwrap().is_err());
        drop(request);
        assert!(
            t.ivars().0.get(),
            "closing cancels without waiting for callbacks"
        );
        // Independent callback state is all that can survive a dismissed view.
        d.fail(timeout());
        let _: () = send![&*d,URLSession:&*t,task:&*t,didCompleteWithError:None::<&AnyObject>];
        assert!(
            d.ivars()
                .0
                .lock()
                .unwrap()
                .result
                .as_ref()
                .unwrap()
                .is_err()
        );
    }
}
