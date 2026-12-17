//! Opt-in frame-cost probe for lab scenes (`KINEMA_LAB_FRAMES=1`).
//!
//! Measures the CPU time from the start of the lab view's render to the end of
//! its paint (render, layout, prepaint and paint of the lab tree; not GPU
//! submission or presentation), and how many frames the scene drew. Every two
//! seconds it prints one line to stderr:
//! `lab-frames: 58 frames in 2.0 s, cpu median 3.1 ms, p95 4.0 ms, max 5.2 ms`.
//! Use it to compare one interaction under two implementations; absolute
//! numbers depend on the build profile and machine.
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    AnyView, App, AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, Window,
    canvas, div,
};

/// A production root (the `browse-live` main window) under the probe: the
/// probe brackets the whole window's render to paint. Without
/// `KINEMA_LAB_FRAMES` it only forwards to the inner view.
pub(super) struct Probed {
    inner: AnyView,
    probe: Option<FrameProbe>,
}

impl Probed {
    pub(super) fn wrap(inner: AnyView, cx: &mut App) -> Entity<Self> {
        cx.new(|_| Self {
            inner,
            probe: FrameProbe::from_env(),
        })
    }
}

impl Render for Probed {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        if let Some(probe) = &self.probe {
            probe.begin();
        }
        div()
            .size_full()
            .child(self.inner.clone())
            .children(self.probe.as_ref().map(FrameProbe::end))
    }
}

const REPORT_EVERY: Duration = Duration::from_secs(2);

#[derive(Clone)]
pub(super) struct FrameProbe {
    started: Rc<Cell<Option<Instant>>>,
    samples: Rc<RefCell<Vec<f32>>>,
    window: Rc<Cell<Instant>>,
}

impl FrameProbe {
    /// A probe when `KINEMA_LAB_FRAMES` is set.
    pub(super) fn from_env() -> Option<Self> {
        std::env::var_os("KINEMA_LAB_FRAMES").map(|_| Self {
            started: Rc::default(),
            samples: Rc::default(),
            window: Rc::new(Cell::new(Instant::now())),
        })
    }

    /// Call first thing in the lab view's render.
    pub(super) fn begin(&self) {
        self.started.set(Some(Instant::now()));
    }

    /// Add as the last child of the lab root: its paint closes the sample.
    pub(super) fn end(&self) -> impl IntoElement {
        let probe = self.clone();
        canvas(
            |_, _, _| (),
            move |_, _, _, _| {
                if let Some(start) = probe.started.take() {
                    probe
                        .samples
                        .borrow_mut()
                        .push(start.elapsed().as_secs_f32() * 1000.);
                }
                let since = probe.window.get().elapsed();
                if since >= REPORT_EVERY {
                    let mut samples = std::mem::take(&mut *probe.samples.borrow_mut());
                    probe.window.set(Instant::now());
                    if samples.is_empty() {
                        return;
                    }
                    samples.sort_by(f32::total_cmp);
                    let at = |q: f32| samples[((samples.len() - 1) as f32 * q).round() as usize];
                    eprintln!(
                        "lab-frames: {} frames in {:.1} s, cpu median {:.2} ms, p95 {:.2} ms, max {:.2} ms",
                        samples.len(),
                        since.as_secs_f32(),
                        at(0.5),
                        at(0.95),
                        at(1.0),
                    );
                }
            },
        )
        .absolute()
        .size_0()
    }
}
