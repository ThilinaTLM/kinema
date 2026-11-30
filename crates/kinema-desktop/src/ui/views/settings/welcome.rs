//! First-run welcome: a skippable sequence of sheets hosted by the main window.
//!
//! Every control is the Settings window's own piece (credential rows, entry
//! card, Debrid select, player choice, libmpv check, cache limit), driven by the
//! same `SettingsWindow` actions, so there is one implementation of each.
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
    fn fields(self, debrid: Account) -> Vec<&'static str> {
        match self {
            Self::Metadata => vec![Account::Tmdb.label(), WELCOME_FIELD],
            Self::Debrid => vec!["Debrid", debrid.label(), WELCOME_FIELD],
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

/// The credential row for the selected debrid service.
fn debrid_account(kind: DebridKind) -> Account {
    match kind {
        DebridKind::RealDebrid => Account::RealDebrid,
        DebridKind::AllDebrid => Account::AllDebrid,
    }
}

impl SettingsWindow {
    /// A welcome host for the main window; it renders only the sheet.
    pub fn welcome(
        coordinator: Entity<AppCoordinator>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut view = Self::build(coordinator, Section::General, true, window, cx);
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
        // A half-typed secret never follows the user to another step.
        self.cancel_secret_entry(cx);
        cx.notify();
    }
    /// Done stays open when the cache limit is invalid or the save cannot be
    /// submitted (the error shows on the sheet). Skip always closes: a failed
    /// save only means the welcome shows again on the next start.
    pub fn finish_welcome(&mut self, state: WelcomeState, cx: &mut Context<Self>) {
        self.cancel_secret_entry(cx);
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
    pub(super) fn cancel_secret_entry(&mut self, cx: &mut Context<Self>) {
        if self.editing.take().is_some() {
            self.secret.update(cx, clear_secret);
            self.secret_user.update(cx, clear_secret);
        }
    }

    fn welcome_body(&self, step: WelcomeStep, p: theme::Palette, cx: &Context<Self>) -> Div {
        let weak = cx.entity().downgrade();
        let body = div().flex().flex_col().gap(s::S12);
        match step {
            WelcomeStep::Metadata => body
                .child(text(
                    "Kinema browses with Cinemeta out of the box. It needs no account or token.",
                    p.foreground,
                ))
                .child(text(
                    "TMDB is optional and adds richer details, artwork, cast and similar titles. \
                     It needs your own API Read Access Token: the long token under themoviedb.org \
                     → Settings → API, not the short API key. Kinema keeps it only in the OS keyring.",
                    p.muted_foreground,
                ))
                .child(self.account_row(Account::Tmdb, cx))
                .children(self.secret_entry(Some(&[Account::Tmdb]), p, weak))
                .child(about::tmdb_attribution(p)),
            WelcomeStep::Debrid => {
                let account = debrid_account(self.settings.debrid);
                body.child(text(
                    "Streams play through a debrid service. Choose yours, add its API key, then \
                     Test it. The key is stored only in the OS keyring, never in settings or logs.",
                    p.muted_foreground,
                ))
                .child(row("Debrid", self.debrid.clone()))
                .child(self.account_row(account, cx))
                .children(self.secret_entry(Some(&[account]), p, weak))
                .child(text(
                    "No account yet? Skip this step and add one later in Settings › Accounts.",
                    p.subtle_foreground,
                ))
            }
            WelcomeStep::Playback => {
                let embedded = self.settings.player == PlayerChoice::Embedded;
                body.child(self.player_row(weak.clone()))
                    .child(text(
                        playback::player_preview(&self.settings.player),
                        p.muted_foreground,
                    ))
                    .child(self.libmpv_status(p, weak))
                    .when(!embedded, |el| {
                        el.child(text(
                            "Only Embedded MPV needs libmpv. External players are separate programs; Kinema does not check for them here.",
                            p.subtle_foreground,
                        ))
                    })
            }
            WelcomeStep::Storage => body
                .child(text(
                    "Playback downloads into a managed media cache. The limit bounds how much it \
                     may hold (20 GiB by default). Settings › Storage can clean unused files.",
                    p.muted_foreground,
                ))
                .child(self.limit_row())
                .child(self.usage_line(p, cx))
                .child(self.location_line(p)),
        }
    }

    pub(super) fn welcome_sheet(&self, cx: &Context<Self>) -> AnyElement {
        let Some(welcome) = &self.welcome else {
            return div().into_any_element();
        };
        let p = *theme::palette(cx);
        let step = welcome.step;
        let weak = cx.entity().downgrade();
        let (skip, back, next, dismiss) = (weak.clone(), weak.clone(), weak.clone(), weak);
        let errors: Vec<AnyElement> = step
            .fields(debrid_account(self.settings.debrid))
            .into_iter()
            .filter_map(|field| {
                let message = self.errors.get(field)?;
                Some(
                    div()
                        .text(TextSize::Sm)
                        .text_color(p.destructive)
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
                    .text(TextSize::Sm)
                    .weight(Weight::Medium)
                    .text_color(p.muted_foreground)
                    .child(step.progress()),
            )
            .body(self.welcome_body(step, p, cx))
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
        // dismissal; `KinemaWelcome` unbinds them (see `bind_keys`).
        div()
            .id("welcome-host")
            .key_context("KinemaWelcome")
            .absolute()
            .inset_0()
            .child(sheet)
            .into_any_element()
    }
}
