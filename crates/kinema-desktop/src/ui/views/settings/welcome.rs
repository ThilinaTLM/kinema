//! The welcome page: one required question ("How do you want to watch?"), then
//! only what that answer needs. The main window hosts it in place of its pages
//! and owns the header with **Skip setup**.
//!
//! Every control is the Settings page's own piece (the connect panel, the
//! service rows, the player cards), driven by the same `SettingsView` actions,
//! so there is one implementation of each.
use super::services::{Service, ServiceState};
use super::*;
use crate::settings::WelcomeState;
use crate::ui::primitives::button::{ButtonSize, ButtonVariant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WelcomeStep {
    /// Which debrid service, or just browse.
    #[default]
    Choose,
    /// Paste the token of the chosen service.
    Connect(DebridKind),
    /// Only after connecting, and only when the player cannot start.
    Player,
    /// Optional: TMDB and the subtitle language.
    Extras,
}

/// The welcome finished (completed or skipped); the host removes the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WelcomeClosed(pub WelcomeState);
impl EventEmitter<WelcomeClosed> for SettingsView {}

pub(super) struct Welcome {
    step: WelcomeStep,
    /// The step's main control: focused when the step opens.
    primary: FocusHandle,
}
pub(super) const WELCOME_FIELD: &str = "Setup";

impl SettingsView {
    /// The welcome page for the main window.
    pub fn welcome(
        coordinator: Entity<AppCoordinator>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut view = Self::build(coordinator, Section::Streaming, true, window, cx);
        let primary = cx.focus_handle().tab_stop(true);
        view.pending_focus = Some(primary.clone());
        view.welcome = Some(Welcome {
            step: WelcomeStep::Choose,
            primary,
        });
        view
    }
    pub fn welcome_step(&self) -> Option<WelcomeStep> {
        self.welcome.as_ref().map(|w| w.step)
    }
    pub fn welcome_go(&mut self, step: WelcomeStep, cx: &mut Context<Self>) {
        let Some(welcome) = &mut self.welcome else {
            return;
        };
        welcome.step = step;
        let primary = welcome.primary.clone();
        // A half-typed secret never follows the user to another step.
        self.close_connect(cx);
        self.scroll.set_offset(Point::default());
        self.pending_focus = Some(primary);
        match step {
            WelcomeStep::Connect(kind) => {
                let service = Service::of_debrid(kind);
                self.open_connect(service, None, cx);
                if self.service_state(service, cx) != ServiceState::Unavailable {
                    self.pending_focus = Some(self.secret.read(cx).focus_handle(cx));
                }
            }
            WelcomeStep::Player => self.rescan_players(cx),
            WelcomeStep::Choose | WelcomeStep::Extras => {}
        }
        cx.notify();
    }
    /// Back (Esc, or a remote's Back): closes an open extra, then returns to
    /// the question. On the question it does nothing: only Skip setup skips.
    pub(crate) fn welcome_back(&mut self, cx: &mut Context<Self>) {
        match self.welcome_step() {
            Some(WelcomeStep::Extras) if self.connect.is_some() => {
                self.close_connect(cx);
                self.pending_focus = self.welcome.as_ref().map(|w| w.primary.clone());
            }
            None | Some(WelcomeStep::Choose) => {}
            Some(_) => self.welcome_go(WelcomeStep::Choose, cx),
        }
    }
    /// The answer to the question: connect `kind`, or go on with it when it
    /// is already connected (the setup guide run again).
    fn welcome_choose(&mut self, kind: DebridKind, cx: &mut Context<Self>) {
        let service = Service::of_debrid(kind);
        if is_saved(&self.service_state(service, cx)) {
            self.use_for_streams(service, cx);
            self.welcome_go(self.after_connect(), cx);
        } else {
            self.welcome_go(WelcomeStep::Connect(kind), cx);
        }
    }
    /// A connect panel finished. `true` when it was the page's own step, which
    /// then moves on; the service the user picked is the one streams use.
    pub(super) fn welcome_connected(&mut self, service: Service, cx: &mut Context<Self>) -> bool {
        match self.welcome_step() {
            Some(WelcomeStep::Connect(kind)) if service.debrid() == Some(kind) => {
                self.use_for_streams(service, cx);
                self.welcome_go(self.after_connect(), cx);
                true
            }
            _ => false,
        }
    }
    fn after_connect(&self) -> WelcomeStep {
        if self.player_missing().is_some() {
            WelcomeStep::Player
        } else {
            WelcomeStep::Extras
        }
    }
    /// Completed stays open when the save cannot be submitted (the error shows
    /// on the page). Skip always closes: a failed save only means the welcome
    /// shows again on the next start.
    pub fn finish_welcome(&mut self, state: WelcomeState, cx: &mut Context<Self>) {
        self.close_connect(cx);
        self.settings.welcome = state;
        self.save(WELCOME_FIELD, cx);
        if state == WelcomeState::Completed && self.errors.contains_key(WELCOME_FIELD) {
            return;
        }
        tracing::debug!(?state, "UI welcome closed");
        cx.emit(WelcomeClosed(state));
    }

    /// The question's three answers.
    fn welcome_choices(&self, primary: FocusHandle, cx: &Context<Self>) -> Div {
        let p = theme::palette(cx);
        let m = theme::metrics(cx);
        let mut first = Some(primary);
        let mut choices = div().flex().flex_col().gap(s::S12);
        for kind in [DebridKind::RealDebrid, DebridKind::AllDebrid] {
            let service = Service::of_debrid(kind);
            let detail = if is_saved(&self.service_state(service, cx)) {
                "Already connected".into()
            } else {
                service.site().into()
            };
            let logo = img(service.logo())
                .size(theme::layout::settings::LEAD_SLOT)
                .object_fit(ObjectFit::Contain)
                .into_any_element();
            let weak = cx.entity().downgrade();
            choices = choices.child(
                choice(
                    ("welcome-choose", kind as usize),
                    logo,
                    service.name(),
                    detail,
                    p,
                    &m,
                )
                .when_some(first.take(), Pressable::focus_handle)
                .on_click(move |_, _, cx| {
                    let _ = weak.update(cx, |this, cx| this.welcome_choose(kind, cx));
                }),
            );
        }
        let weak = cx.entity().downgrade();
        choices.child(
            choice(
                "welcome-browse",
                Icon::new(IconName::Compass)
                    .size(theme::layout::settings::LEAD_ICON)
                    .color(p.ink_2)
                    .into_any_element(),
                "Just browse for now",
                "Look around and save titles. Connect an account when you want to play.".into(),
                p,
                &m,
            )
            .on_click(move |_, _, cx| {
                let _ = weak.update(cx, |this, cx| this.welcome_go(WelcomeStep::Extras, cx));
            }),
        )
    }

    /// The connect card, or what to do when the keyring cannot be reached.
    fn welcome_connect(
        &self,
        service: Service,
        primary: FocusHandle,
        compact: bool,
        cx: &Context<Self>,
    ) -> Div {
        let p = theme::palette(cx);
        let card = div()
            .p(s::S20)
            .rounded(theme::radius::POPOVER)
            .bg(p.surface_1)
            .shadow(theme::lighting::rim(p));
        if self.service_state(service, cx) == ServiceState::Unavailable {
            let weak = cx.entity().downgrade();
            return card
                .flex()
                .flex_col()
                .items_start()
                .gap(s::S12)
                .child(text(
                    "Can't reach your system keyring. Unlock it, then check again. If it still \
                     fails, restart Kinema.",
                    p.err,
                ))
                .child(
                    Button::new("welcome-keyring-recheck", "Check again")
                        .variant(ButtonVariant::Primary)
                        .size(ButtonSize::Md)
                        .focus_handle(primary)
                        .on_click(move |_, _, cx| {
                            let _ = weak.update(cx, |this, cx| this.recheck_all(cx));
                        }),
                );
        }
        card.children(
            self.connect
                .as_ref()
                .filter(|panel| panel.service == service)
                .map(|panel| self.connect_panel(panel, false, compact, p, cx)),
        )
    }

    fn welcome_player(&self, compact: bool, cx: &Context<Self>) -> Div {
        let weak = cx.entity().downgrade();
        let checking = self.players.scanning() || self.environment.libmpv == Check::Checking;
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(s::S12)
            .child(div().w_full().child(self.player_cards(compact, cx)))
            .child(
                Button::new("welcome-player-recheck", "Check again")
                    .size(ButtonSize::Md)
                    .busy(checking)
                    .on_click(move |_, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.rescan_players(cx);
                            this.check_environment(cx);
                        });
                    }),
            )
    }

    /// Title and lead of `step`, as things are now.
    pub(super) fn welcome_heading(
        &self,
        step: WelcomeStep,
        cx: &App,
    ) -> (SharedString, SharedString) {
        match step {
            WelcomeStep::Choose => (
                "How do you want to watch?".into(),
                "Kinema plays movies and shows through a debrid service: a paid account that \
                 fetches releases and streams them to you. Which one do you have?"
                    .into(),
            ),
            WelcomeStep::Connect(kind) => {
                let name = Service::of_debrid(kind).name();
                (
                    format!("Connect {name}").into(),
                    format!(
                        "Kinema keeps this in your system keyring and sends it only to {name}."
                    )
                    .into(),
                )
            }
            WelcomeStep::Player => match self.player_missing() {
                Some(missing) => ("One thing is missing".into(), missing.message().into()),
                None if self.player_ready() => (
                    "Your player is ready".into(),
                    "You can change it later in Settings.".into(),
                ),
                None => ("Checking your player".into(), "This takes a moment.".into()),
            },
            WelcomeStep::Extras => (
                if self.debrid_verified(cx) && self.player_ready() {
                    "You're ready to watch"
                } else {
                    "Ready to browse"
                }
                .into(),
                "Two optional extras. You can change them later in Settings.".into(),
            ),
        }
    }

    /// Centred in the window both ways; taller content scrolls from the top.
    pub(super) fn welcome_page(&self, window: &mut Window, cx: &Context<Self>) -> AnyElement {
        let Some(Welcome { step, primary }) = &self.welcome else {
            return div().into_any_element();
        };
        let (step, primary) = (*step, primary.clone());
        let m = theme::metrics(cx);
        let p = *theme::palette(cx);
        let compact = theme::layout::window_class(window).is_compact();
        let safe = overscan(&m);
        let (title, lead) = self.welcome_heading(step, cx);
        let go = |id: &'static str, label: &'static str, to: WelcomeStep| {
            let weak = cx.entity().downgrade();
            Button::new(id, label).on_click(move |_, _, cx| {
                let _ = weak.update(cx, |this, cx| this.welcome_go(to, cx));
            })
        };
        let back = || go("welcome-back", "Back", WelcomeStep::Choose).variant(ButtonVariant::Ghost);
        let footer = div().flex().items_center().justify_between().gap(s::S12);
        let (content, footer) = match step {
            WelcomeStep::Choose => (self.welcome_choices(primary, cx), None),
            WelcomeStep::Connect(kind) => (
                self.welcome_connect(Service::of_debrid(kind), primary, compact, cx),
                Some(
                    footer.child(back()).child(
                        go("welcome-later", "Do this later", WelcomeStep::Extras)
                            .variant(ButtonVariant::Ghost),
                    ),
                ),
            ),
            WelcomeStep::Player => (
                self.welcome_player(compact, cx),
                Some(
                    footer.child(back()).child(
                        go("welcome-next", "Continue", WelcomeStep::Extras)
                            .variant(ButtonVariant::Primary)
                            .focus_handle(primary),
                    ),
                ),
            ),
            WelcomeStep::Extras => {
                let weak = cx.entity().downgrade();
                let content = div()
                    .child(rows::list(
                        "welcome-extras",
                        "Optional extras",
                        [
                            self.service_row(Service::Tmdb, compact, cx),
                            self.first_language_row(cx),
                        ],
                        &p,
                    ))
                    .child(div().mt(s::S12).child(about::tmdb_line(&p)));
                let done = Button::new("welcome-done", "Start browsing")
                    .variant(ButtonVariant::Primary)
                    .focus_handle(primary)
                    .on_click(move |_, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.finish_welcome(WelcomeState::Completed, cx)
                        });
                    });
                (content, Some(footer.child(back()).child(done)))
            }
        };
        let mut errors: Vec<_> = self.errors.iter().collect();
        errors.sort();
        let errors = errors.into_iter().map(|(field, message)| {
            div()
                .mt(s::S12)
                .text_at(TextRole::BodySm, &m)
                .text_color(p.err)
                .child(format!("{field}: {message}"))
        });
        let column = div()
            .m_auto()
            .flex_none()
            .w_full()
            .max_w(theme::layout::settings::WELCOME_MAX_WIDTH)
            .child(
                div()
                    .mb(s::S24)
                    .flex()
                    .flex_col()
                    .gap(s::S8)
                    .text_center()
                    .child(
                        div()
                            .id("welcome-title")
                            .role(Role::Heading)
                            .aria_label(title.clone())
                            .text_at(TextRole::Headline, &m)
                            .weight(Weight::Bold)
                            .child(title),
                    )
                    .child(div().text_color(p.ink_2).child(lead)),
            )
            .child(content)
            .children(errors)
            .children(footer.map(|footer| footer.mt(s::S24)));
        div()
            .id("welcome-page")
            .role(Role::ScrollView)
            .aria_label("Set up Kinema")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .on_scroll_wheel(self.wheel.listener(&self.scroll, Axis::Y, window, cx))
            .flex()
            .flex_col()
            .px(s::S16.max(safe.x))
            .py(s::S24.max(safe.y))
            .text_color(p.ink_1)
            .font_family(typography::UI_FAMILY)
            .text_at(TextRole::Body, &m)
            // A remote has no Tab: the arrows walk the controls.
            .on_key_down(|event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "down" => window.focus_next(cx),
                    "up" => window.focus_prev(cx),
                    _ => return,
                }
                cx.stop_propagation();
            })
            .child(self.wheel.probe(&self.scroll))
            .child(self.focus_reveal.start())
            .child(column)
            .child(self.focus_reveal.end(&self.scroll))
            .into_any_element()
    }
}

/// A credential is stored and was not refused.
fn is_saved(state: &ServiceState) -> bool {
    matches!(
        state,
        ServiceState::Connected(_)
            | ServiceState::NotChecked
            | ServiceState::Checking
            | ServiceState::Unreachable
            | ServiceState::CheckFailed
    )
}

/// One answer: a full-width button with a logo, a name and a line of help.
fn choice(
    id: impl Into<ElementId>,
    lead: AnyElement,
    name: &'static str,
    detail: SharedString,
    p: &theme::Palette,
    m: &Metrics,
) -> Pressable {
    Pressable::new(id, Role::Button)
        .name(name)
        .aria_description(detail.clone())
        .fill(StateFill::hover(p.surface_1, p.surface_2))
        .shadow(theme::lighting::rim(p))
        .rounded(theme::radius::POPOVER)
        .flex()
        .items_center()
        .gap(theme::layout::settings::COLUMN_GAP)
        .p(s::S16)
        .child(
            div()
                .flex_none()
                .size(theme::layout::settings::LEAD_SLOT)
                .flex()
                .items_center()
                .justify_center()
                .child(lead),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_at(TextRole::Body, m)
                        .weight(Weight::Semibold)
                        .child(name),
                )
                .child(
                    div()
                        .text_at(TextRole::BodySm, m)
                        .text_color(p.ink_3)
                        .child(detail),
                ),
        )
        .child(Icon::new(IconName::ChevronRight).color(p.ink_3))
}
