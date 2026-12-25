use crate::support::*;

#[test]
fn stops_after_one_attempt_when_the_app_cooperates() {
    let (s, r) = setup(0);
    let o = run(&s, &r, &Cancellation::default());
    assert!(o.settled);
    assert_eq!(1, o.attempts);
}

#[test]
fn retries_until_a_stubborn_app_gives_up() {
    let (s, r) = setup(1);
    let o = run(&s, &r, &Cancellation::default());
    assert!(o.settled);
    assert_eq!(3, o.attempts);
}

#[test]
fn gives_up_after_the_budget_and_reports_what_it_saw() {
    let (s, r) = setup(99);
    let o = run(&s, &r, &Cancellation::default());
    assert!(!o.settled);
    assert_eq!(4, o.attempts);
    assert_eq!(4, o.observed.len());
    for r in o.observed {
        assert_eq!(CURRENT, r);
    }
}

#[test]
fn honours_the_configured_schedule() {
    let (s, _) = setup(99);
    let delay = Arc::new(FakeDelay::default());
    let scheduler = RetryScheduler {
        system: s,
        delay: delay.clone(),
    };
    scheduler
        .run(
            1234,
            &[0, 250],
            right().work_area,
            || Ok(()),
            &Cancellation::default(),
            WindowState::Normal,
            Rect::default(),
        )
        .unwrap();
    assert_eq!(vec![0, 250], *delay.waited.lock().unwrap());
}

#[test]
fn an_empty_expected_rect_means_a_single_attempt() {
    let (s, r) = setup(0);
    let o = r
        .run(
            1234,
            &DEFAULT_RETRY_MS,
            Rect::default(),
            || {
                let _ = &s;
                Ok(())
            },
            &Cancellation::default(),
            WindowState::Normal,
            Rect::default(),
        )
        .unwrap();
    assert!(o.settled);
    assert_eq!(1, o.attempts);
}

#[test]
fn stops_immediately_when_the_window_never_existed() {
    let (_, r) = setup(99);
    let o = r
        .run(
            9999,
            &DEFAULT_RETRY_MS,
            right().work_area,
            || Ok(()),
            &Cancellation::default(),
            WindowState::Normal,
            Rect::default(),
        )
        .unwrap();
    assert!(!o.settled);
    assert_eq!(0, o.attempts);
}

#[test]
fn stops_when_the_window_disappears_after_an_attempt_has_run() {
    let (s, _) = setup(99);
    let r = RetryScheduler {
        system: s.clone(),
        delay: Arc::new(RemovingDelay {
            system: s.clone(),
            calls: Mutex::new(0),
        }),
    };
    let o = run(&s, &r, &Cancellation::default());
    assert!(!o.settled);
    assert_eq!(1, o.attempts);
}

#[test]
fn cancellation_during_the_wait_produces_an_outcome_not_an_exception() {
    let (s, _) = setup(0);
    let r = RetryScheduler {
        system: s.clone(),
        delay: Arc::new(CancellingDelay),
    };
    let o = run(&s, &r, &Cancellation::default());
    assert!(!o.settled);
    assert_eq!(0, o.attempts);
    assert!(o.observed.is_empty());
}

#[test]
fn cancellation_stops_the_retry_loop() {
    let (_, r) = setup(99);
    let cancel = Cancellation::default();
    let o = r
        .run(
            1234,
            &DEFAULT_RETRY_MS,
            right().work_area,
            || {
                cancel.cancel();
                Ok(())
            },
            &cancel,
            WindowState::Normal,
            Rect::default(),
        )
        .unwrap();
    assert!(!o.settled);
    assert_eq!(1, o.attempts);
}

#[test]
fn maximized_settles_on_the_first_attempt_despite_the_dwm_invisible_resize_border() {
    let (s, r) = setup(0);
    let o = max_run(&s, &r, true, Rect::new(2992, -8, 4928, 1056));
    assert!(o.settled);
    assert_eq!(1, o.attempts);
}

#[test]
fn maximized_keeps_retrying_if_the_show_state_never_actually_becomes_maximized() {
    let (s, r) = setup(0);
    let o = max_run(&s, &r, false, right().work_area);
    assert!(!o.settled);
    assert_eq!(4, o.attempts);
}

#[test]
fn maximized_keeps_retrying_if_it_lands_maximized_on_the_wrong_monitor() {
    let (s, r) = setup(0);
    let o = max_run(&s, &r, true, CURRENT);
    assert!(!o.settled);
    assert_eq!(4, o.attempts);
}

#[test]
fn normal_still_requires_the_exact_rect_and_ignores_a_near_miss() {
    let (s, r) = setup(0);
    let o = r
        .run(
            1234,
            &DEFAULT_RETRY_MS,
            right().work_area,
            || {
                s.set_observed_bounds(1234, right().work_area.translate(2, 0));
                Ok(())
            },
            &Cancellation::default(),
            WindowState::Normal,
            right().bounds,
        )
        .unwrap();
    assert!(!o.settled);
    assert_eq!(4, o.attempts);
}

fn setup(fights: usize) -> (Arc<FakeWindowSystem>, RetryScheduler) {
    let s = Arc::new(FakeWindowSystem::default());
    s.add(1234, CURRENT, 0);
    s.edit(1234, |w| {
        w.fights_back_to = Some(CURRENT);
        w.fights_for_attempts = fights;
    });
    let r = RetryScheduler {
        system: s.clone(),
        delay: Arc::new(FakeDelay::default()),
    };
    (s, r)
}
fn run(s: &FakeWindowSystem, r: &RetryScheduler, c: &Cancellation) -> RetryOutcome {
    r.run(
        1234,
        &DEFAULT_RETRY_MS,
        right().work_area,
        || {
            s.set_observed_bounds(1234, right().work_area);
            Ok(())
        },
        c,
        WindowState::Normal,
        Rect::default(),
    )
    .unwrap()
}
fn max_run(s: &FakeWindowSystem, r: &RetryScheduler, max: bool, actual: Rect) -> RetryOutcome {
    r.run(
        1234,
        &DEFAULT_RETRY_MS,
        right().work_area,
        || {
            s.edit(1234, |w| w.style = if max { style::MAXIMIZE } else { 0 });
            s.set_observed_bounds(1234, actual);
            Ok(())
        },
        &Cancellation::default(),
        WindowState::Maximized,
        right().bounds,
    )
    .unwrap()
}
struct RemovingDelay {
    system: Arc<FakeWindowSystem>,
    calls: Mutex<usize>,
}
impl Delay for RemovingDelay {
    fn wait(&self, _: i32, _: &Cancellation) {
        let mut n = self.calls.lock().unwrap();
        *n += 1;
        if *n == 2 {
            self.system.remove(1234);
        }
    }
}
struct CancellingDelay;
impl Delay for CancellingDelay {
    fn wait(&self, _: i32, c: &Cancellation) {
        c.cancel();
    }
}
