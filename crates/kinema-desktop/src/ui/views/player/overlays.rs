//! Track, chapter and speed menus.
use super::*;

impl PlayerWindow {
    pub(super) fn menu_open(&self) -> bool {
        self.menu.is_some() || self.help_focus.is_some()
    }
    pub(super) fn toggle_menu(
        &mut self,
        kind: MenuKind,
        pointer: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let same = self.menu.as_ref().is_some_and(|open| open.kind == kind);
        if let Some(open) = self.menu.take() {
            open.menu.update(cx, |menu, cx| menu.dismiss(window, cx));
        }
        if same {
            return;
        }
        if matches!(kind, MenuKind::Subtitles | MenuKind::More) {
            self.refresh_online_key(cx);
        }
        let items = self.menu_items(kind, window, cx);
        if items.is_empty() {
            return;
        }
        let menu = cx.new(|cx| Menu::new(items, window, cx).opened_by_pointer(pointer));
        let dismissed = cx.subscribe(&menu, |this, _, _: &DismissEvent, cx| {
            this.menu = None;
            cx.notify();
        });
        self.menu = Some(OpenMenu {
            kind,
            menu,
            _dismissed: dismissed,
        });
        self.activity(cx);
    }
    pub(super) fn menu_items(
        &self,
        kind: MenuKind,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<MenuItem> {
        let view = cx.weak_entity();
        let action = |label: String, shortcut: Option<String>, checked: bool, run: MenuRun| {
            let view = view.clone();
            let item = MenuItem::action(label, move |_, cx| {
                let run = run.clone();
                let _ = view.update(cx, |view, cx| run(view, cx));
            })
            .checked(checked);
            match shortcut {
                Some(keys) => item.shortcut(keys),
                None => item,
            }
        };
        let position = self.state.position;
        match kind {
            MenuKind::More => self.more_items(window, cx),
            MenuKind::Chapters => {
                let current = chapter_index(&self.state.chapters, position);
                self.state
                    .chapters
                    .iter()
                    .enumerate()
                    .map(|(i, chapter)| {
                        let time = chapter.time;
                        action(
                            chapter_label(i, chapter),
                            Some(format_clock(time)),
                            current == Some(i),
                            Rc::new(move |view, cx| view.seek_to(time, cx)),
                        )
                    })
                    .collect()
            }
            MenuKind::Subtitles | MenuKind::Audio => {
                let subtitles = kind == MenuKind::Subtitles;
                let wanted = if subtitles {
                    TrackKind::Subtitle
                } else {
                    TrackKind::Audio
                };
                let tracks: Vec<_> = self
                    .state
                    .tracks
                    .iter()
                    .filter(|t| t.kind == wanted)
                    .collect();
                let names = kinema_core::tracks::MediaNames {
                    title: &self.title.name,
                    episode_name: self.title.episode_name.as_deref(),
                };
                let online = self.online.track_ids(self.state.media_generation);
                let labels = track_labels(wanted, &tracks, Some(names), online);
                let mut items = Vec::new();
                if subtitles {
                    let none_selected = !self
                        .state
                        .tracks
                        .iter()
                        .any(|t| t.kind == wanted && t.selected);
                    items.push(action(
                        "Off".into(),
                        None,
                        none_selected,
                        Rc::new(|view, cx| view.command(|p| p.select_subtitle(None), cx)),
                    ));
                }
                for (track, label) in tracks.into_iter().zip(labels) {
                    let id = track.id;
                    // The dimmed right column shows the source/format.
                    items.push(action(
                        label.primary,
                        label.detail,
                        track.selected,
                        Rc::new(move |view, cx| {
                            if subtitles {
                                view.command(|p| p.select_subtitle(Some(id)), cx)
                            } else {
                                view.command(|p| p.select_audio(Some(id)), cx)
                            }
                        }),
                    ));
                }
                if subtitles {
                    items.push(MenuItem::Separator);
                    items.push(action(
                        "Add file".into(),
                        None,
                        false,
                        Rc::new(|view, cx| view.request_subtitle_files(cx)),
                    ));
                    let weak = view.clone();
                    items.push(
                        MenuItem::action("Search online", move |window, cx| {
                            let _ =
                                weak.update(cx, |view, cx| view.open_subtitle_search(window, cx));
                        })
                        .disabled_because(self.search_unavailable_reason().map(Into::into)),
                    );
                }
                items
            }
            MenuKind::Speed => SPEEDS
                .iter()
                .map(|&speed| {
                    action(
                        speed_label(speed),
                        None,
                        (self.state.speed - speed).abs() < 0.01,
                        Rc::new(move |view, cx| view.command(|p| p.set_speed(speed), cx)),
                    )
                })
                .collect(),
        }
    }

    /// Everything the dock row had no room for, so each action stays reachable.
    fn more_items(&self, window: &Window, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let (fit, volume) = self.dock_layout(window, cx);
        let availability = self.availability();
        let view = cx.weak_entity();
        let entry = |label: String, run: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let view = view.clone();
            MenuItem::action(label, move |window, cx| {
                let _ = view.update(cx, |view, cx| run(view, window, cx));
            })
        };
        let gate = |item: MenuItem, index: usize| {
            item.disabled_because(disabled_reason(index, availability).map(Into::into))
        };
        let mut items = Vec::new();
        if !fit.previous && neighbour_visible(availability.previous_episode) {
            let item = entry("Previous episode".into(), |view, _, cx| {
                view.request_neighbour(NeighbourDirection::Previous, cx);
            });
            items.push(gate(item, PREVIOUS_EPISODE));
        }
        if !fit.next && neighbour_visible(availability.next_episode) {
            let item = entry("Next episode".into(), |view, _, cx| {
                view.request_neighbour(NeighbourDirection::Next, cx);
            });
            items.push(gate(item, NEXT_EPISODE));
        }
        for (shown, index, kind, label) in [
            (fit.subtitles, SUBTITLES, MenuKind::Subtitles, "Subtitles"),
            (fit.audio, AUDIO, MenuKind::Audio, "Audio track"),
            (fit.speed, SPEED, MenuKind::Speed, "Playback speed"),
            (fit.chapters, CHAPTERS, MenuKind::Chapters, "Chapters"),
        ] {
            if shown {
                continue;
            }
            items.push(if control_enabled(index, availability) {
                MenuItem::Submenu {
                    label: label.into(),
                    items: self.menu_items(kind, window, cx),
                }
            } else {
                gate(entry(label.into(), |_, _, _| {}), index)
            });
        }
        if volume.is_none() {
            items.push(if availability.backend {
                MenuItem::Submenu {
                    label: "Volume".into(),
                    items: self.volume_items(cx),
                }
            } else {
                gate(entry("Volume".into(), |_, _, _| {}), VOLUME)
            });
        }
        if !fit.fullscreen {
            let label = if window.is_fullscreen() {
                "Exit full screen"
            } else {
                "Full screen"
            };
            items.push(entry(label.into(), |_, window, _| {
                window.toggle_fullscreen()
            }));
        }
        if !fit.help {
            items.push(entry(
                "Keyboard & mouse shortcuts".into(),
                |view, window, cx| view.open_help(window, cx),
            ));
        }
        items
    }

    /// Mute and fixed levels, where the slider does not fit.
    fn volume_items(&self, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let view = cx.weak_entity();
        let current = displayed_volume(self.volume_requested, self.state.volume, Instant::now());
        let mute = view.clone();
        let mut items = vec![
            MenuItem::action("Mute", move |_, cx| {
                let _ = mute.update(cx, |view, cx| view.command(Player::toggle_mute, cx));
            })
            .checked(self.state.muted),
            MenuItem::Separator,
        ];
        for level in VOLUME_LEVELS {
            let view = view.clone();
            items.push(
                MenuItem::action(format!("{level:.0}%"), move |_, cx| {
                    let _ = view.update(cx, |view, cx| view.request_volume(level, cx));
                })
                .checked((current - level).abs() < 0.5),
            );
        }
        items
    }
}
