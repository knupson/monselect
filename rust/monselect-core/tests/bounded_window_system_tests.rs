use crate::support::*;

#[test]
fn abandons_a_call_that_never_returns_within_budget() {
    let f = fixture();
    let start = std::time::Instant::now();
    assert!(matches!(
        f.b.set_placement(1, ShowCommand::Normal, Rect::default()),
        Err(Error::Unresponsive(_))
    ));
    assert!(start.elapsed() < std::time::Duration::from_secs(2));
    f.release();
}

#[test]
fn rejects_a_second_call_against_the_same_handle_while_the_first_is_stuck() {
    let f = fixture();
    assert!(matches!(
        f.b.set_placement(1, ShowCommand::Normal, Rect::default()),
        Err(Error::Unresponsive(_))
    ));
    let start = std::time::Instant::now();
    let e = f.b.set_style(1, 0).unwrap_err();
    assert!(matches!(e, Error::Unresponsive(_)));
    assert!(start.elapsed() < BUDGET);
    assert!(e.to_string().contains("otra llamada"));
    f.release();
}

#[test]
fn a_stuck_window_does_not_block_calls_against_a_different_window() {
    let f = fixture();
    assert!(matches!(
        f.b.set_placement(1, ShowCommand::Normal, Rect::default()),
        Err(Error::Unresponsive(_))
    ));
    f.inner
        .block
        .store(false, std::sync::atomic::Ordering::SeqCst);
    f.b.set_placement(2, ShowCommand::Normal, Rect::default())
        .unwrap();
    f.release();
}

#[test]
fn recovers_once_the_abandoned_call_actually_returns() {
    let f = fixture();
    assert!(matches!(
        f.b.set_placement(1, ShowCommand::Normal, Rect::default()),
        Err(Error::Unresponsive(_))
    ));
    f.release();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    let mut last = f.b.set_style(1, 0);
    while last.is_err() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(10));
        last = f.b.set_style(1, 0);
    }
    assert!(last.is_ok());
}

#[test]
fn propagates_the_inner_exception_type_when_the_call_fails_fast() {
    let inner = Arc::new(Controllable::default());
    inner
        .block
        .store(false, std::sync::atomic::Ordering::SeqCst);
    inner.fail.store(true, std::sync::atomic::Ordering::SeqCst);
    let b = BoundedWindowSystem::new(inner, std::time::Duration::from_secs(1));
    let e = b
        .set_placement(1, ShowCommand::Normal, Rect::default())
        .unwrap_err();
    assert!(matches!(e, Error::System(_)));
    assert_eq!("boom", e.to_string());
}

#[test]
fn forwards_reads_and_fast_writes_to_the_inner_system_unchanged() {
    let inner = Arc::new(FakeWindowSystem::default());
    inner.add(1, Rect::new(0, 0, 100, 100), 0);
    let b = BoundedWindowSystem::new(inner.clone(), std::time::Duration::from_secs(1));
    assert!(b.is_window(1));
    assert!(b.is_visible(1));
    assert_eq!(inner.get_bounds(1), b.get_bounds(1));
    let target = Rect::new(10, 10, 50, 50);
    b.set_placement(1, ShowCommand::Normal, target).unwrap();
    assert!(inner.calls().iter().any(|c| c.starts_with("SetPlacement")));
    assert_eq!(target, inner.window(1).normal_position);
}

const BUDGET: std::time::Duration = std::time::Duration::from_millis(50);
#[derive(Default)]
struct Controllable {
    gate: (Mutex<bool>, std::sync::Condvar),
    block: std::sync::atomic::AtomicBool,
    fail: std::sync::atomic::AtomicBool,
    calls: std::sync::atomic::AtomicUsize,
}
impl Controllable {
    fn release(&self) {
        *self.gate.0.lock().unwrap() = true;
        self.gate.1.notify_all();
    }
}
impl WindowSystem for Controllable {
    fn process_id_of(&self, _: isize) -> u32 {
        1
    }
    fn start_ticks_of(&self, _: u32) -> i64 {
        1
    }
    fn is_window(&self, _: isize) -> bool {
        true
    }
    fn is_visible(&self, _: isize) -> bool {
        true
    }
    fn get_bounds(&self, _: isize) -> Rect {
        Rect::default()
    }
    fn get_visible_bounds(&self, _: isize) -> Rect {
        Rect::default()
    }
    fn set_square_corners(&self, _: isize) {}
    fn get_style(&self, _: isize) -> u32 {
        0
    }
    fn get_ex_style(&self, _: isize) -> u32 {
        0
    }
    fn has_owner(&self, _: isize) -> bool {
        false
    }
    fn measure_content_inset(&self, _: isize) -> i32 {
        0
    }
    fn set_style(&self, _: isize, _: u32) -> Result<()> {
        Ok(())
    }
    fn apply_frame_change(&self, _: isize) -> Result<()> {
        Ok(())
    }
    fn show(&self, _: isize, _: ShowCommand) -> Result<()> {
        Ok(())
    }
    fn set_placement(&self, _: isize, _: ShowCommand, _: Rect) -> Result<()> {
        self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if self.block.load(std::sync::atomic::Ordering::SeqCst) {
            let guard = self.gate.0.lock().unwrap();
            let (_guard, wait) = self
                .gate
                .1
                .wait_timeout_while(guard, std::time::Duration::from_secs(2), |open| !*open)
                .unwrap();
            assert!(
                !wait.timed_out(),
                "El test no liberó el gate dentro del plazo"
            );
        }
        if self.fail.load(std::sync::atomic::Ordering::SeqCst) {
            Err(Error::System("boom".into()))
        } else {
            Ok(())
        }
    }
}
struct Fixture {
    inner: Arc<Controllable>,
    b: BoundedWindowSystem,
}
impl Fixture {
    fn release(&self) {
        self.inner.release();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.release();
    }
}
fn fixture() -> Fixture {
    let inner = Arc::new(Controllable::default());
    inner.block.store(true, std::sync::atomic::Ordering::SeqCst);
    let b = BoundedWindowSystem::new(inner.clone(), BUDGET);
    Fixture { inner, b }
}
