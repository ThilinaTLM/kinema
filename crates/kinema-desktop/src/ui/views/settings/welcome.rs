//! First-run welcome: a skippable sequence of sheets hosted by the main window.
//!
//! Every control is the Settings window's own piece (the Services rows and
//! their connect panel, the player cards, the libmpv check, the storage limit
//! and folder), driven by the same `SettingsWindow` actions, so there is one
//! implementation of each.
use super::services::Service;
use super::*;
use crate::settings::WelcomeState;
use crate::ui::primitives::button::ButtonVariant;
use crate::ui::primitives::sheet::Sheet;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WelcomeStep {
    #[default]
    Metadata,
    Debrid,
    Playback,
    Storage,
}
impl WelcomeStep {
    pub const ALL: [Self; 4] = [Self::Metadata, Self::Debrid, Self::Playback, Self::Storage];
    pub fn label(self) -> &'static str {
        match self {
            Self::Metadata => "Metadata",
            Self::Debrid => "Debrid",
            Self::Playback => "Playback",
            Self::Storage => "Storage",
        }
    }
    fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }
    pub fn next(self) -> Option<Self> {
        Self::ALL.get(self.index() + 1).copied()
    }
    pub fn previous(self) -> Option<Self> {
        self.index().checked_sub(1).map(|i| Self::ALL[i])
    }
    /// "Step 2 of 4 · Debrid"
    pub fn progress(self) -> String {
        format!(
            "Step {} of {} · {}",
            self.index() + 1,
            Self::ALL.len(),
            self.label()
        )
    }
    /// Error fields shown on this step (field errors stay per field, as in Settings).
    fn fields(self) -> Vec<&'static str> {
        match self {
            Self::Metadata => vec![Service::Tmdb.name(), "Search with", WELCOME_FIELD],
            Self::Debrid => vec![
                "Debrid",
                "Streams",
                Service::RealDebrid.name(),
                Service::AllDebrid.name(),
                WELCOME_FIELD,
            ],
            Self::Playback => vec!["Player", WELCOME_FIELD],
            Self::Storage => vec!["Cache limit", WELCOME_FIELD],
        }
    }
}

/// The welcome finished (completed or skipped); the host removes the sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WelcomeClosed(pub WelcomeState);
impl EventEmitter<WelcomeClosed> for SettingsWindow {}

pub(super) struct Welcome {
    pub(super) step: WelcomeStep,
    /// Next/Done: focused when the sheet opens.
    primary: FocusHandle,
}
pub(super) const WELCOME_FIELD: &str = "Setup";

impl SettingsWindow {
    /// A welcome host for the main window; it renders only the sheet.
    pub fn welcome(
        coordinator: Entity<AppCoordinator>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut view = Self::build(coordinator, Section::Services, true, window, cx);
        view.welcome = Some(Welcome {
            step: WelcomeStep::Metadata,
            primary: cx.focus_handle().tab_stop(true),
        });
        view
    }
    pub fn welcome_step(&self) -> Option<WelcomeStep> {
        self.welcome.as_ref().map(|w| w.step)
    }
    pub fn welcome_go(&mut self, step: WelcomeStep, cx: &mut Context<Self>) {
        if let Some(welcome) = &mut self.welcome {
            welcome.step = step;
        }
        // The Playback step shows the same player cards as Settings.
        if step == WelcomeStep::Playback {
            self.rescan_players(cx);
        }
        // A half-typed secret never follows the user to another step.
        self.close_connect(cx);
        cx.notify();
    }
    /// Done stays open when the cache limit is invalid or the save cannot be
    /// submitted (the error shows on the sheet). Skip always closes: a failed
    /// save only means the welcome shows again on the next start.
    pub fn finish_welcome(&mut self, state: WelcomeState, cx: &mut Context<Self>) {
        self.close_connect(cx);
        if state == WelcomeState::Completed {
            self.apply_limit(cx);
            if self.errors.contains_key("Cache limit") {
                return;
            }
        }
        self.settings.welcome = state;
        self.save(WELCOME_FIELD, cx);
        if state == WelcomeState::Completed && self.errors.contains_key(WELCOME_FIELD) {
            return;
        }
        tracing::debug!(?state, "UI welcome closed");
        cx.emit(WelcomeClosed(state));
    }
    fn welcome_body(
        &self,
        step: WelcomeStep,
        p: theme::Palette,
        compact: bool,
        cx: &Context<Self>,
    ) -> Div {
        let weak = cx.entity().downgrade();
        let m = theme::metrics(cx);
        let body = div()
            .flex()
            .flex_col()
            .gap(s::S12)
            // The sheet sets the base step; TV reads one up.
            .when(m.type_step > 0, |el| el.text_at(TextRole::Body, &m));
        let row = |service: Service| {
            self.service_row(service, &self.service_state(service, cx), compact, cx)
        };
        match step {
            WelcomeStep::Metadata => body
                .child(text(
                    "Kinema browses with Cinemeta out of the box. TMDB is optional and adds \
                     artwork, cast and episode details with your own API read token.",
                    p.ink_2,
                ))
                .child(rows::list(
                    "welcome-titles",
                    "Titles",
                    [services::cinemeta_row(), row(Service::Tmdb)],
                    &p,
                ))
                .child(about::tmdb_attribution(p)),
            WelcomeStep::Debrid => body
                .child(text(
                    "Streams play through a debrid service. Connect one; the first you \
                     connect is used for streams.",
                    p.ink_2,
                ))
                .child(rows::list(
                    "welcome-streams",
                    "Streams",
                    [row(Service::RealDebrid), row(Service::AllDebrid)],
                    &p,
                ))
                .child(text(
                    "No account yet? Skip this step and connect one later in Settings › Services.",
                    p.ink_3,
                )),
            WelcomeStep::Playback => body
                .child(self.player_cards(compact, cx))
                .child(self.libmpv_status(p, weak)),
            WelcomeStep::Storage => body
                .child(text(
                    "Playback downloads into a managed media folder. The limit bounds how much \
                     it may hold. Settings › Storage can clean unused files.",
                    p.ink_2,
                ))
                .child(rows::list(
                    "welcome-storage",
                    "Storage",
                    [self.limit_setting(&p, cx), self.folder_row(&p)],
                    &p,
                ))
                .child(self.usage_line(p, cx)),
        }
    }

    pub(super) fn welcome_sheet(&self, window: &Window, cx: &Context<Self>) -> AnyElement {
        let m = theme::metrics(cx);
        let Some(welcome) = &self.welcome else {
            return div().into_any_element();
        };
        let p = *theme::palette(cx);
        let step = welcome.step;
        let weak = cx.entity().downgrade();
        let (skip, back, next, dismiss) = (weak.clone(), weak.clone(), weak.clone(), weak);
        let compact = theme::layout::window_class(window).is_compact();
        let errors: Vec<AnyElement> = step
            .fields()
            .into_iter()
            .filter_map(|field| {
                let message = self.errors.get(field)?;
                Some(
                    div()
                        .text_at(TextRole::BodySm, &m)
                        .text_color(p.err)
                        .child(format!("{field}: {message}"))
                        .into_any_element(),
                )
            })
            .collect();
        let primary = match step.next() {
            Some(following) => Button::new("welcome-next", "Next").on_click(move |_, _, cx| {
                let _ = next.update(cx, |this, cx| this.welcome_go(following, cx));
            }),
            None => Button::new("welcome-done", "Done").on_click(move |_, _, cx| {
                let _ = next.update(cx, |this, cx| {
                    this.finish_welcome(WelcomeState::Completed, cx)
                });
            }),
        }
        .variant(ButtonVariant::Primary)
        .focus_handle(welcome.primary.clone());
        let sheet = Sheet::new("welcome-sheet", "Welcome to Kinema")
            .initial_focus(welcome.primary.clone())
            .on_dismiss(move |_, cx| {
                let _ = dismiss.update(cx, |this, cx| {
                    this.finish_welcome(WelcomeState::Skipped, cx)
                });
            })
            .body(
                div()
                    .text_at(TextRole::Overline, &m)
                    .text_color(p.accent_text)
                    .child(typography::caps(step.progress())),
            )
            .body(self.welcome_body(step, p, compact, cx))
            .when(!errors.is_empty(), |sheet| {
                sheet.body(div().flex().flex_col().gap(s::S4).children(errors))
            })
            .footer(
                Button::new("welcome-skip", "Skip setup")
                    .variant(ButtonVariant::Ghost)
                    .on_click(move |_, _, cx| {
                        let _ = skip.update(cx, |this, cx| {
                            this.finish_welcome(WelcomeState::Skipped, cx)
                        });
                    }),
            )
            .when_some(step.previous(), |sheet, previous| {
                sheet.footer(
                    Button::new("welcome-back", "Back").on_click(move |_, _, cx| {
                        let _ = back.update(cx, |this, cx| this.welcome_go(previous, cx));
                    }),
                )
            })
            .footer(primary);
        // Main-window Tab/Esc bindings would bypass the sheet's focus trap and
        // dismissal; `KinemaSheet` unbinds them (see `bind_keys`).
        div()
            .id("welcome-host")
            .key_context("KinemaSheet")
            .absolute()
            .inset_0()
            .child(sheet)
            .into_any_element()
    }
}
