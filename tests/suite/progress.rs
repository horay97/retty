use std::time::{Duration, Instant};

use retty_app::progress::{Bar, Look, Progress, TIMEOUT};

use crate::support::Suite;

const SETTLED: Duration = Duration::from_millis(500);

fn reported(reports: &[(u8, Option<u8>)]) -> (Progress, Instant) {
    let start = Instant::now();
    let mut progress = Progress::default();
    for (index, &(state, percent)) in reports.iter().enumerate() {
        progress.report(state, percent, start + SETTLED * index as u32);
    }
    (progress, start + SETTLED * reports.len() as u32)
}

fn settled(reports: &[(u8, Option<u8>)]) -> Option<Bar> {
    let (progress, now) = reported(reports);
    progress.bar(now)
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

pub fn register(suite: &mut Suite) {
    suite.area("progress", |suite| {
        suite.test("set-fills-to-the-percentage", || {
            let bar = settled(&[(1, Some(40))]).expect("a bar");
            assert!(close(bar.start, 0.0) && close(bar.width, 0.4) && !bar.moving, "{bar:?}");
            assert_eq!(bar.look, Look::Normal);
        });

        suite.test("remove-hides-the-bar", || {
            assert_eq!(settled(&[(1, Some(40)), (0, None)]), None);
            assert_eq!(settled(&[]), None);
        });

        suite.test("error-and-pause-keep-the-last-percentage", || {
            let error = settled(&[(1, Some(70)), (2, None)]).expect("a bar");
            assert!(close(error.width, 0.7) && error.look == Look::Error, "{error:?}");
            let paused = settled(&[(1, Some(70)), (4, None)]).expect("a bar");
            assert!(close(paused.width, 0.7) && paused.look == Look::Paused, "{paused:?}");
            let given = settled(&[(1, Some(70)), (2, Some(20))]).expect("a bar");
            assert!(close(given.width, 0.2), "{given:?}");
        });

        suite.test("pause-without-a-percentage-fills-the-bar", || {
            let bar = settled(&[(4, None)]).expect("a bar");
            assert!(close(bar.start, 0.0) && close(bar.width, 1.0) && bar.look == Look::Paused, "{bar:?}");
        });

        suite.test("busy-and-unknown-errors-sweep", || {
            for reports in [&[(3, None)][..], &[(2, None)], &[(1, Some(50)), (3, None)]] {
                let (progress, now) = reported(reports);
                let mut starts = Vec::new();
                for step in 0..=26 {
                    let bar = progress.bar(now + Duration::from_millis(100) * step).expect("a bar");
                    assert!(bar.moving && close(bar.width, 0.3), "{reports:?} {bar:?}");
                    assert!((0.0..=0.7 + 1e-3).contains(&bar.start), "{reports:?} {bar:?}");
                    starts.push(bar.start);
                }
                let (low, high) = starts.iter().fold((1.0f32, 0.0f32), |(l, h), &s| (l.min(s), h.max(s)));
                assert!(low < 0.05 && high > 0.65, "the sweep crosses the pane: {starts:?}");
            }
            assert_eq!(settled(&[(2, None)]).unwrap().look, Look::Error);
        });

        suite.test("busy-then-error-shows-the-percentage-before", || {
            let bar = settled(&[(1, Some(30)), (3, None), (2, None)]).expect("a bar");
            assert!(close(bar.width, 0.3) && !bar.moving && bar.look == Look::Error, "{bar:?}");
        });

        suite.test("a-new-percentage-eases-from-the-shown-fill", || {
            let start = Instant::now();
            let mut progress = Progress::default();
            progress.report(1, Some(20), start);
            let changed = start + SETTLED;
            progress.report(1, Some(80), changed);
            let at = |ms: u64| progress.bar(changed + Duration::from_millis(ms)).unwrap();
            assert!(close(at(0).width, 0.2) && at(0).moving, "{:?}", at(0));
            let (early, late) = (at(60).width, at(120).width);
            assert!(0.2 < early && early < late && late < 0.8, "{early} {late}");
            assert!(early - 0.2 > late - early, "it eases out: {early} {late}");
            assert!(close(at(180).width, 0.8) && !at(180).moving, "{:?}", at(180));
        });

        suite.test("first-report-shows-at-once", || {
            let start = Instant::now();
            let mut progress = Progress::default();
            progress.report(1, Some(60), start);
            let bar = progress.bar(start).unwrap();
            assert!(close(bar.width, 0.6) && !bar.moving, "{bar:?}");
        });

        suite.test("a-report-lasts-fifteen-seconds", || {
            let start = Instant::now();
            let mut progress = Progress::default();
            progress.report(1, Some(10), start);
            assert_eq!(progress.expires(), Some(start + TIMEOUT));
            assert!(progress.bar(start + TIMEOUT - Duration::from_millis(1)).is_some());
            assert_eq!(progress.bar(start + TIMEOUT), None);
            progress.report(1, Some(20), start + Duration::from_secs(10));
            assert!(progress.bar(start + TIMEOUT + Duration::from_secs(5)).is_some(), "a report restarts it");
            let mut stale = Progress::default();
            stale.report(1, Some(90), start);
            stale.report(2, None, start + TIMEOUT);
            let bar = stale.bar(start + TIMEOUT).unwrap();
            assert!(bar.moving && close(bar.width, 0.3), "an expired percentage is not kept: {bar:?}");
        });
    });
}
