//! Top bar and dock chrome.
use super::responsive;
use super::*;
use crate::ui::blocks::window_frame::{self, WindowControls};
use crate::ui::primitives::button::ButtonSize;
use crate::ui::primitives::overlay::{Anchored, Placement};
use crate::ui::primitives::{Badge, BadgeTone};

impl PlayerWindow {
    /// Measure with the bundled typography, not a character-count breakpoint.
    /// Remove the optional episode name before applying normal end truncation.
    /// The budget is the frame's panel (not the window surface, which also
    /// holds the client frame's shadow) minus the title row's insets and controls.
    pub(super) fn chrome_title(&self, window: &Window, cx: &App) -> String {
        let text_width = |text: &str, size: TextRole, weight: Weight| {
            let mut font = font(typography::UI_FAMILY);
            font.weight = weight.value();
            let run = TextRun {
                len: text.len(),
                font,
                color: Rgba::default().into(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            window
                .text_system()
                .shape_line(text.to_owned().into(), size.size(), &[run], None)
                .width
        };
        let kind = window_frame::frame_kind(window, cx);
        // Mirrors the title row: leading and trailing padding, the gap and
        // either the frame's window controls or the player's own close button.
        let trailing = if kind.draws_controls() {
            window_frame::controls_width(window, cx)
        } else {
            s::S32
        };
        let width = window_frame::content_size(window, cx).width;
        let insets = responsive::insets(width, metrics(cx).density);
        let available = width
            - (insets.side + kind.leading_inset(window))
            - insets.title_end
            - s::S12
            - trailing
            - self.title.episodes_code().map_or(Pixels::ZERO, |code| {
                // The episodes badge: measured in the larger title face, so
                // the estimate errs towards a shorter title, plus its insets
                // and the row gap.
                text_width(&code, TextRole::Body, Weight::Semibold) + s::S6 * 2. + s::S12
            });
        title_for_width(
            &self.title,
            text_width(&self.title.full, TextRole::Body, Weight::Semibold),
            available,
        )
        .to_owned()
    }

    pub(super) fn chrome(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::cinema();
        let fullscreen = window.is_fullscreen();
        let seekable = self.can_seek();
        let duration = self.state.duration.filter(|d| *d > 0.);
        let shown = displayed_position(
            self.scrub,
            self.state.position,
            duration.unwrap_or(0.),
            Instant::now(),
        );
        let chapter = chapter_index(&self.state.chapters, shown).map(|i| {
            format!(
                "{:02}  {}",
                i + 1,
                chapter_label(i, &self.state.chapters[i])
            )
        });
        let subtitle_on = self
            .state
            .tracks
            .iter()
            .any(|t| t.kind == TrackKind::Subtitle && t.selected);
        // Definite geometry: the menu opens above the dock's top-right corner,
        // aligned with its right edge (no measured-bounds round trip).
        let frame = window_frame::content_bounds(window, cx);
        let density = metrics(cx).density;
        let insets = responsive::insets(frame.size.width, density);
        let slots = responsive::slots(density);
        let (fit, volume_top) = self.dock_layout(window, cx);
        let frame_kind = window_frame::frame_kind(window, cx);
        let dock_extent = if self.dock_height > Pixels::default() {
            self.dock_height
        } else {
            DOCK_ESTIMATE
        };
        let menu_anchor = point(
            frame.right() - insets.side,
            frame.bottom() - insets.bottom - dock_extent,
        );
        let dock_entity = cx.entity();
        // (compact item, full wording for the tooltip)
        let subtitle_full = self.subtitle_notice.map(|(notice, _)| notice.full());
        let neighbour_text = self.neighbour_notice_text();
        // Hidden outside episodes, untracked and external playback; otherwise
        // disabled, enabled or busy. Built here so the row below borrows nothing.
        let neighbour_button = |direction: NeighbourDirection,
                                index: usize,
                                id: &'static str,
                                icon: IconName,
                                shortcut: Sid| {
            let state = self.neighbour_state(direction);
            neighbour_visible(state).then(|| {
                self.control(index, id, icon, shortcuts::tooltip(shortcut))
                    .busy(state == NeighbourState::Busy)
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.request_neighbour(direction, cx);
                    }))
            })
        };
        let previous_episode = neighbour_button(
            NeighbourDirection::Previous,
            PREVIOUS_EPISODE,
            "player-previous-episode",
            IconName::SkipBack,
            Sid::PreviousEpisode,
        )
        .filter(|_| fit.previous);
        let next_episode = neighbour_button(
            NeighbourDirection::Next,
            NEXT_EPISODE,
            "player-next-episode",
            IconName::SkipForward,
            Sid::NextEpisode,
        )
        .filter(|_| fit.next);
        let notice = if self.progress.as_ref().is_some_and(|p| p.notice) {
            Some((
                StatusItem::warning("Not saved"),
                "Progress could not be saved",
            ))
        } else if let Some((text, warning)) = self.neighbour_note_text() {
            Some((
                if warning {
                    StatusItem::warning(text)
                } else {
                    StatusItem::text(text)
                },
                text,
            ))
        } else if let Some(text) = neighbour_text.as_deref() {
            Some((StatusItem::warning(text), text))
        } else if let (Some((notice, _)), Some(full)) =
            (self.subtitle_notice, subtitle_full.as_deref())
        {
            Some((
                if notice.warn() {
                    StatusItem::warning(notice.short())
                } else {
                    StatusItem::text(notice.short())
                },
                full,
            ))
        } else if self.state.paused_for_cache {
            Some((StatusItem::text("Buffering…"), "Buffering…"))
        } else if self.control_notice
            || (self.state.error.is_some() && !terminal_failure(false, &self.state))
        {
            Some((
                StatusItem::warning("Control failed"),
                "Control unavailable — try again",
            ))
        } else if self.state.ended {
            Some((
                StatusItem::text("Finished"),
                "Finished · Replay to watch again",
            ))
        } else if !seekable && !self.state.loading {
            Some((StatusItem::text("No seeking"), "Seeking unavailable"))
        } else {
            None
        };
        let requested = self
            .delay_requested
            .filter(|(_, since)| since.elapsed() < timing::REQUEST_PENDING)
            .map(|(delay, _)| format!("Subtitle delay {delay:+.1}s"))
            .or_else(|| {
                self.speed_requested
                    .filter(|(_, since)| since.elapsed() < timing::REQUEST_PENDING)
                    .map(|(speed, _)| format!("Speed {}", speed_label(speed)))
            });
        let summary = self.buffer_summary();
        let detail = [
            notice.as_ref().map_or("", |(_, full)| *full),
            summary.as_str(),
            requested.as_deref().unwrap_or(""),
        ]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
        // Outside the control row only a notice is worth the chapter's place.
        let show_status = fit.status_in_row || notice.is_some() || requested.is_some();
        let status_items: Vec<StatusItem> = notice
            .map(|(item, _)| item)
            .into_iter()
            .chain(
                transfer_items(&self.state, &self.transfer)
                    .into_iter()
                    .filter(|_| fit.status_in_row),
            )
            .chain(requested.map(StatusItem::text))
            .collect();
        let icon_sm = metrics(cx).icon_sm;
        let status = div()
            .id("player-status")
            .flex_1()
            .w(Pixels::ZERO)
            .min_w_0()
            .overflow_hidden()
            .flex()
            .items_center()
            .gap(s::S12)
            .px(s::S8)
            .text(TextRole::BodySm)
            .font_features(FontFeatures(vec![("tnum".into(), 1)].into()))
            .text_color(p.ink_2)
            .children(status_items.into_iter().map(|item| {
                let color = if item.warn { p.warn } else { p.ink_2 };
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(s::S4)
                    .text_color(color)
                    .when_some(item.icon, |el, icon| {
                        el.child(Icon::new(icon).size(icon_sm).color(color))
                    })
                    .child(item.text)
            }))
            .when(!fit.status_in_row, |el| el.justify_center())
            .when(!detail.is_empty(), |el| {
                el.tooltip(crate::ui::primitives::tooltip::tooltip(detail))
            });
        let (row_status, timeline_status) = if fit.status_in_row {
            (Some(status), None)
        } else {
            (None, show_status.then_some(status))
        };
        let slot = |width: Pixels, button: Button| {
            div()
                .w(width)
                .flex()
                .flex_none()
                .justify_center()
                .child(button)
        };
        // Fixed-width slots: the cluster's intrinsic width collapses under the
        // shared Button's negative focus-ring margins (verified on a capture), so
        // every utility sits in a slot whose width does not depend on measurement.
        let utilities = div()
            .relative()
            .flex_none()
            .flex()
            .items_center()
            .gap(s::S4)
            .when(fit.help, |el| {
                el.child(slot(
                    slots.icon,
                    self.control(
                        HELP,
                        "player-shortcut-help",
                        IconName::Keyboard,
                        format!(
                            "Keyboard & mouse shortcuts ({})",
                            shortcuts::entry(Sid::ShowHelp).keys
                        ),
                    )
                    .on_click(cx.listener(|view, _, window, cx| view.open_help(window, cx))),
                ))
            })
            .when(fit.chapters, |el| {
                el.child(slot(
                    slots.icon,
                    self.control(CHAPTERS, "player-chapters", IconName::Menu, "Chapters")
                        .on_click(cx.listener(|view, event: &ClickEvent, window, cx| {
                            view.toggle_menu(MenuKind::Chapters, !event.is_keyboard(), window, cx)
                        })),
                ))
            })
            .when(fit.subtitles, |el| {
                el.child(slot(
                    slots.subtitles,
                    self.text_control(
                        SUBTITLES,
                        "player-subtitles",
                        "CC",
                        "Subtitles",
                        subtitle_on,
                    )
                    .on_click(cx.listener(
                        |view, event: &ClickEvent, window, cx| {
                            view.toggle_menu(MenuKind::Subtitles, !event.is_keyboard(), window, cx)
                        },
                    )),
                ))
            })
            .when(fit.audio, |el| {
                el.child(slot(
                    slots.audio,
                    self.text_control(AUDIO, "player-audio", "Audio", "Audio track", false)
                        .on_click(cx.listener(|view, event: &ClickEvent, window, cx| {
                            view.toggle_menu(MenuKind::Audio, !event.is_keyboard(), window, cx)
                        })),
                ))
            })
            .when(fit.speed, |el| {
                el.child(slot(
                    slots.speed,
                    self.text_control(
                        SPEED,
                        "player-speed",
                        speed_label(self.state.speed),
                        "Playback speed",
                        (self.state.speed - 1.).abs() > 0.01,
                    )
                    .on_click(cx.listener(
                        |view, event: &ClickEvent, window, cx| {
                            view.toggle_menu(MenuKind::Speed, !event.is_keyboard(), window, cx)
                        },
                    )),
                ))
            })
            .when(fit.fullscreen, |el| {
                el.child(slot(
                    slots.icon,
                    self.control(
                        FULLSCREEN,
                        "player-fullscreen",
                        if fullscreen {
                            IconName::ExitFullscreen
                        } else {
                            IconName::Fullscreen
                        },
                        shortcuts::tooltip(Sid::ToggleFullscreen),
                    )
                    .on_click(|_, window, _| window.toggle_fullscreen()),
                ))
            })
            .when(fit.more, |el| {
                el.child(slot(
                    slots.icon,
                    self.control(MORE, "player-more", IconName::MoreHorizontal, "More")
                        .on_click(cx.listener(|view, event: &ClickEvent, window, cx| {
                            view.toggle_menu(MenuKind::More, !event.is_keyboard(), window, cx)
                        })),
                ))
            });
        div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .justify_between()
            .child(
                // Mirrors the dock: contrast-safe backing under the title row,
                // then a fade down into the video instead of a hard band edge.
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .gap(s::S12)
                    .pl(insets.side + frame_kind.leading_inset(window))
                    .pr(insets.title_end)
                    .pt(insets.top)
                    .pb(s::S4)
                    .occlude()
                    .bg(p.scrim)
                    // The title row is the window's title bar with client
                    // decorations: drag layer behind, our controls at the end.
                    .when(frame_kind.header_is_titlebar(), |el| {
                        el.child(window_frame::DragRegion::new("player-drag"))
                    })
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom(-TOP_FADE)
                            .h(TOP_FADE)
                            .bg(linear_gradient(
                                180.,
                                linear_color_stop(p.scrim, 0.),
                                linear_color_stop(transparent(p.scrim), 1.),
                            )),
                    )
                    .child(
                        // The title, then the badge of a combined-episode file
                        // right beside it.
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(s::S12)
                            .child(
                                div()
                                    .min_w_0()
                                    .text(TextRole::Body)
                                    .weight(Weight::Semibold)
                                    .truncate()
                                    .child(self.chrome_title(window, cx)),
                            )
                            .when_some(self.title.episodes_code(), |el, code| {
                                el.child(Badge::new(code).tone(BadgeTone::OnArt).over_art(true))
                            }),
                    )
                    .when(!frame_kind.draws_controls(), |el| {
                        el.child(
                            self.control(CLOSE, "player-close", IconName::Close, "Close player")
                                .on_click(|_, window, _| window.remove_window()),
                        )
                    })
                    .when(frame_kind.draws_controls(), |el| {
                        el.child(WindowControls::new())
                    }),
            )
            .child(
                // Edge-attached, full-bleed scrim fading up into the video; the
                // approved `.dock` is only inset content, with no card or border.
                div()
                    .id("player-dock-scrim")
                    .occlude()
                    .w_full()
                    .flex_none()
                    .relative()
                    .pt(s::S8)
                    .pb(insets.bottom)
                    .px(insets.side)
                    // Opaque-enough backing keeps text/buttons contrast-safe; the
                    // fade above it ends at the same colour, so there is no edge.
                    .bg(p.scrim)
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(-DOCK_FADE)
                            .h(DOCK_FADE)
                            .bg(linear_gradient(
                                180.,
                                linear_color_stop(transparent(p.scrim), 0.),
                                linear_color_stop(p.scrim, 1.),
                            )),
                    )
                    .on_hover(cx.listener(|view, hovered: &bool, _, cx| {
                        view.dock_hover = *hovered;
                        view.activity(cx);
                    }))
                    .child(
                        div()
                            .id("player-dock")
                            .relative()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(s::S12)
                                    .text(TextRole::BodySm)
                                    .weight(Weight::Medium)
                                    .tabular()
                                    .text_color(p.ink_2)
                                    .child(div().w(s::S48 + s::S16).child(format_clock(shown)))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_center()
                                            .text(TextRole::Body)
                                            .weight(Weight::Semibold)
                                            .text_color(p.ink_1)
                                            .children(chapter.filter(|_| timeline_status.is_none()))
                                            .children(
                                                timeline_status
                                                    .map(|status| div().flex().child(status)),
                                            ),
                                    )
                                    .child(div().w(s::S48 + s::S16).text_right().child(
                                        match duration {
                                            Some(d) if seekable => format_remaining(shown, d),
                                            _ => "—:—".into(),
                                        },
                                    )),
                            )
                            .child(self.timeline(window, cx))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(s::S4)
                                    .child(
                                        self.control(
                                            PLAY,
                                            "player-play",
                                            if self.state.paused || self.state.ended {
                                                IconName::Play
                                            } else {
                                                IconName::Pause
                                            },
                                            shortcuts::tooltip(Sid::TogglePlayback),
                                        )
                                        .variant(ButtonVariant::Disc)
                                        .size(ButtonSize::Lg)
                                        .on_click(
                                            cx.listener(|view, _, _, cx| view.toggle_playback(cx)),
                                        ),
                                    )
                                    .children(previous_episode)
                                    .child(
                                        self.control(
                                            BACK,
                                            "player-back",
                                            IconName::SeekBack,
                                            shortcuts::tooltip(Sid::SeekBack),
                                        )
                                        .on_click(
                                            cx.listener(|view, _, _, cx| view.seek(-10., cx)),
                                        ),
                                    )
                                    .child(
                                        self.control(
                                            FORWARD,
                                            "player-forward",
                                            IconName::SeekForward,
                                            shortcuts::tooltip(Sid::SeekForward),
                                        )
                                        .on_click(cx.listener(|view, _, _, cx| view.seek(10., cx))),
                                    )
                                    .children(next_episode)
                                    .children(row_status)
                                    .when(!fit.status_in_row, |el| el.child(div().flex_1()))
                                    .child(utilities),
                            )
                            .child(
                                canvas(
                                    move |bounds, _, cx| {
                                        dock_entity.update(cx, |view, _| {
                                            view.dock_height = bounds.size.height
                                        })
                                    },
                                    |_, _, _, _| {},
                                )
                                .absolute()
                                .size_full(),
                            ),
                    ),
            )
            // After the bottom scrim/fade so the floating volume paints and hit-tests above it.
            .children(volume_top.map(|top| self.volume_panel(top, window, cx)))
            .when_some(self.menu.as_ref(), |el, open| {
                el.child(
                    Anchored::point("player-menu", menu_anchor)
                        .placement(Placement::TOP_END)
                        .offset(s::S8)
                        .presentation(open.menu.read(cx).presentation())
                        .child(open.menu.clone()),
                )
            })
            .into_any_element()
    }
}
