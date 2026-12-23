//! Names a collection: a new one (optionally with its first title) or an
//! existing one.
use crate::{
    controllers::coordinator::{AppCoordinator, CollectionNaming},
    ui::primitives::{
        button::{Button, ButtonVariant},
        field::Field,
        sheet::Sheet,
        text_input::{TextInput, TextInputEvent},
    },
};
use gpui::{prelude::*, *};
use kinema_core::library::{CollectionKey, collection_name};

pub(crate) struct CollectionSheet {
    coordinator: Entity<AppCoordinator>,
    naming: CollectionNaming,
    input: Entity<TextInput>,
    /// Shown after the first try to save, then kept current.
    checked: bool,
    _subscription: Subscription,
}
pub(crate) struct CollectionSheetClosed;
impl EventEmitter<CollectionSheetClosed> for CollectionSheet {}

impl CollectionSheet {
    pub(crate) fn new(
        coordinator: Entity<AppCoordinator>,
        naming: CollectionNaming,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = match &naming {
            CollectionNaming::New(_) => String::new(),
            CollectionNaming::Rename(id) => coordinator
                .read(cx)
                .my_kinema
                .collection_label(CollectionKey::Custom(*id)),
        };
        let input = cx.new(|cx| {
            let mut input = TextInput::new(window, cx);
            input.set_label("Collection name", cx);
            input.set_placeholder("Horror night", cx);
            input.set_text(name, cx);
            input
        });
        let subscription =
            cx.subscribe(&input, |this, _, event: &TextInputEvent, cx| match event {
                TextInputEvent::Submitted => this.save(cx),
                TextInputEvent::Changed => cx.notify(),
                TextInputEvent::Cancelled => cx.emit(CollectionSheetClosed),
                _ => {}
            });
        Self {
            coordinator,
            naming,
            input,
            checked: false,
            _subscription: subscription,
        }
    }
    fn problem(&self, cx: &App) -> Option<&'static str> {
        let except = match &self.naming {
            CollectionNaming::New(_) => None,
            CollectionNaming::Rename(id) => Some(*id),
        };
        let name = self.input.read(cx).text();
        self.coordinator
            .read(cx)
            .my_kinema
            .name_problem(name, except)
    }
    fn save(&mut self, cx: &mut Context<Self>) {
        self.checked = true;
        let name = collection_name(self.input.read(cx).text());
        let (None, Some(name)) = (self.problem(cx), name) else {
            cx.notify();
            return;
        };
        // A rejected write is kept by the coordinator, whose toast offers Retry.
        let _ = self.coordinator.update(cx, |c, cx| match &self.naming {
            CollectionNaming::New(title) => c.create_collection(name, title.as_deref(), cx),
            CollectionNaming::Rename(id) => c.rename_collection(*id, name, cx),
        });
        cx.emit(CollectionSheetClosed);
    }
}

impl Render for CollectionSheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let problem = self.problem(cx).filter(|_| self.checked);
        let (title, action) = match &self.naming {
            CollectionNaming::New(None) => ("New collection".to_owned(), "Create"),
            CollectionNaming::New(Some(title)) => {
                (format!("New collection with {}", title.name()), "Create")
            }
            CollectionNaming::Rename(_) => ("Rename collection".to_owned(), "Rename"),
        };
        let close = cx.entity().downgrade();
        let sheet = Sheet::new("collection-sheet", title)
            .initial_focus(self.input.focus_handle(cx))
            .body(
                Field::new("Name")
                    .error(problem.map(Into::into))
                    .child(self.input.clone()),
            )
            .footer(
                Button::new("collection-cancel", "Cancel")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(CollectionSheetClosed))),
            )
            .footer(
                Button::new("collection-save", action)
                    .variant(ButtonVariant::Primary)
                    .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
            )
            .on_dismiss(move |_, cx| {
                let _ = close.update(cx, |_, cx| cx.emit(CollectionSheetClosed));
            });
        // The main window's Tab and Escape bindings would bypass the sheet's
        // focus trap and dismissal; `KinemaSheet` unbinds them.
        div()
            .id("collection-host")
            .key_context("KinemaSheet")
            .absolute()
            .inset_0()
            .child(sheet)
    }
}
