use crate::windows::{Error, Result};
use ::windows::{
    Win32::{
        Foundation::*,
        System::Threading::GetCurrentThreadId,
        UI::{Accessibility::*, WindowsAndMessaging::*},
    },
    core::BOOL,
};
use std::{
    cell::RefCell,
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};
type Work = Box<dyn FnOnce() + Send>;
struct Context {
    sender: mpsc::Sender<Work>,
    appeared: Arc<dyn Fn(isize) + Send + Sync>,
    destroyed: Arc<dyn Fn(isize) + Send + Sync>,
    last: Instant,
}
thread_local! {static CONTEXT:RefCell<Option<Context>>=const{RefCell::new(None)};}
unsafe extern "system" fn event(
    _: HWINEVENTHOOK,
    event: u32,
    h: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if object != 0 || child != 0 || h.is_invalid() {
        return;
    }
    if event != EVENT_OBJECT_DESTROY && !unsafe { IsWindow(Some(h)) }.as_bool() {
        return;
    }
    CONTEXT.with(|slot| {
        let mut slot = slot.borrow_mut();
        if let Some(c) = slot.as_mut() {
            c.last = Instant::now();
            let cb = if event == EVENT_OBJECT_DESTROY {
                c.destroyed.clone()
            } else {
                c.appeared.clone()
            };
            let handle = h.0 as isize;
            let _ = c.sender.send(Box::new(move || cb(handle)));
        }
    });
}
unsafe fn install() -> [HWINEVENTHOOK; 3] {
    unsafe {
        [
            EVENT_SYSTEM_FOREGROUND,
            EVENT_OBJECT_SHOW,
            EVENT_OBJECT_DESTROY,
        ]
        .map(|e| {
            SetWinEventHook(
                e,
                e,
                None,
                Some(event),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            )
        })
    }
}
unsafe fn unhook(hooks: &[HWINEVENTHOOK; 3]) {
    for h in hooks {
        if !h.is_invalid() {
            let _ = unsafe { UnhookWinEvent(*h) };
        }
    }
}
pub struct WindowWatcher {
    sender: Option<mpsc::Sender<Work>>,
    thread_id: u32,
    hook_done: mpsc::Receiver<()>,
    worker_done: mpsc::Receiver<()>,
}
impl WindowWatcher {
    pub fn start(
        appeared: Arc<dyn Fn(isize) + Send + Sync>,
        destroyed: Arc<dyn Fn(isize) + Send + Sync>,
    ) -> Result<Self> {
        let (sender, receiver) = mpsc::channel::<Work>();
        let (worker_tx, worker_done) = mpsc::channel();
        thread::Builder::new()
            .name("MonSelect.PlacementWorker".into())
            .spawn(move || {
                for work in receiver {
                    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).is_err() {
                        eprintln!("[watcher] excepción no manejada en el trabajo encolado");
                    }
                }
                let _ = worker_tx.send(());
            })?;
        let (ready_tx, ready) = mpsc::sync_channel(1);
        let (hook_tx, hook_done) = mpsc::channel();
        let queue = sender.clone();
        thread::Builder::new()
            .name("MonSelect.WindowWatcher".into())
            .spawn(move || unsafe {
                CONTEXT.with(|slot| {
                    *slot.borrow_mut() = Some(Context {
                        sender: queue,
                        appeared,
                        destroyed,
                        last: Instant::now(),
                    })
                });
                let mut msg = MSG::default();
                let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                let mut hooks = install();
                let timer = SetTimer(None, 0, 60_000, None);
                let _ = ready_tx.send(GetCurrentThreadId());
                loop {
                    let BOOL(status) = GetMessageW(&mut msg, None, 0, 0);
                    if status <= 0 {
                        break;
                    }
                    if msg.message == WM_TIMER {
                        let silent = CONTEXT.with(|s| {
                            s.borrow().as_ref().unwrap().last.elapsed() >= Duration::from_secs(300)
                        });
                        if silent {
                            eprintln!("[watcher] hook re-armado tras cinco minutos sin eventos");
                            unhook(&hooks);
                            hooks = install();
                            CONTEXT
                                .with(|s| s.borrow_mut().as_mut().unwrap().last = Instant::now());
                        }
                    } else {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                if timer != 0 {
                    let _ = KillTimer(None, timer);
                }
                unhook(&hooks);
                CONTEXT.with(|s| *s.borrow_mut() = None);
                let _ = hook_tx.send(());
            })?;
        let thread_id = ready
            .recv_timeout(Duration::from_secs(10))
            .map_err(|e| Error::System(e.to_string()))?;
        Ok(Self {
            sender: Some(sender),
            thread_id,
            hook_done,
            worker_done,
        })
    }
    pub fn post(&self, work: impl FnOnce() + Send + 'static) -> Result<()> {
        self.sender
            .as_ref()
            .ok_or_else(|| Error::System("El watcher está cerrado".into()))?
            .send(Box::new(work))
            .map_err(|e| Error::System(e.to_string()))
    }
    pub fn stop(&mut self) {
        if self.sender.take().is_none() {
            return;
        }
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        let _ = self.hook_done.recv_timeout(Duration::from_secs(2));
        let _ = self.worker_done.recv_timeout(Duration::from_secs(2));
    }
}
impl Drop for WindowWatcher {
    fn drop(&mut self) {
        self.stop();
    }
}
