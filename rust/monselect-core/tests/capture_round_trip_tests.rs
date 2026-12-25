use crate::support::*;

#[test]
fn capturing_then_applying_reproduces_the_exact_visible_pixels() {
    for (frame_inset, bleed) in [(0, 0), (7, 0), (0, 1), (7, 1)] {
        let d = tempdir().unwrap();
        let s = Arc::new(FakeWindowSystem::default());
        let visible = Rect::new(1920, -842, 3000, 102);
        s.add(
            777,
            Rect::new(
                1920 - frame_inset,
                -842,
                3000 + frame_inset,
                102 + frame_inset,
            ),
            OVERLAPPED,
        );
        s.edit(777, |w| w.frame_inset = frame_inset);
        assert_eq!(visible, s.get_visible_bounds(777));
        let w = WindowInfo {
            handle: 777,
            process_id: 100,
            exe_path: Some(r"C:\apps\whatsapp.exe".into()),
            class_name: "WinUIDesktopWin32WindowClass".into(),
            title: "WhatsApp".into(),
            bounds: s.get_bounds(777),
            ..Default::default()
        };
        let r = window_to_rule(
            &w,
            visible,
            vertical().bounds,
            "display3",
            "WhatsApp",
            CaptureOptions {
                bleed,
                ..Default::default()
            },
        )
        .unwrap();
        let t = compute(
            &vertical(),
            WindowState::Normal,
            r.place.rect,
            s.get_bounds(777),
            RectSpace::Monitor,
        );
        let p = WindowPlacer {
            system: s.clone(),
            styles: Arc::new(Mutex::new(StyleStore::new(
                d.path().join("borderless.json"),
            ))),
        };
        p.apply(777, 100, 1, &t, r.bleed.unwrap_or(0)).unwrap();
        assert_eq!(visible, s.get_visible_bounds(777));
    }
}
