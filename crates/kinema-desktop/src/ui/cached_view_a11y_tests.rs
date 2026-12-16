//! A reused cached view (`Entity::cached`) keeps its accessibility subtree,
//! focus and actions (vendored GPUI patch 0015). Without it, every frame that
//! reuses the view from cache drops its nodes, and screen readers and the UI
//! driver lose the controls inside it.

use crate::ui::primitives::button::Button;
use crate::ui::theme;
use ::core::prelude::v1::test;
use gpui::accesskit::{Action, ActionRequest, NodeId, Role, TreeId, TreeUpdate};
use gpui::{prelude::*, *};
use std::{cell::Cell, rc::Rc};

struct Root {
    panel: Entity<Panel>,
    generation: usize,
}

impl Render for Root {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("root")
            .size_full()
            .child(
                div()
                    .id("generation")
                    .role(Role::Label)
                    .aria_label(format!("Generation {}", self.generation)),
            )
            .child(
                self.panel
                    .clone()
                    .cached(StyleRefinement::default().size_full()),
            )
    }
}

struct Panel {
    renders: Rc<Cell<usize>>,
    clicks: Rc<Cell<usize>>,
    focus: FocusHandle,
}

impl Render for Panel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.renders.set(self.renders.get() + 1);
        let clicks = self.clicks.clone();
        div()
            .id("panel")
            .role(Role::Group)
            .aria_label("Panel")
            .child(
                Button::new("save", "Save")
                    .focus_handle(self.focus.clone())
                    .on_click(move |_, _, _| clicks.set(clicks.get() + 1)),
            )
    }
}

fn node(tree: &TreeUpdate, label: &str) -> Option<(NodeId, Role)> {
    tree.nodes
        .iter()
        .find(|(_, node)| node.label() == Some(label))
        .map(|(id, node)| (*id, node.role()))
}

fn parent_of(tree: &TreeUpdate, child: NodeId) -> Option<NodeId> {
    tree.nodes
        .iter()
        .find(|(_, node)| node.children().contains(&child))
        .map(|(id, _)| *id)
}

#[gpui::test]
fn a_reused_cached_view_keeps_its_nodes_focus_and_actions(cx: &mut TestAppContext) {
    cx.update(theme::init);
    let renders = Rc::new(Cell::new(0));
    let clicks = Rc::new(Cell::new(0));
    let window = cx.add_window({
        let (renders, clicks) = (renders.clone(), clicks.clone());
        move |_, cx| Root {
            panel: cx.new(|cx| Panel {
                renders,
                clicks,
                focus: cx.focus_handle(),
            }),
            generation: 0,
        }
    });
    let visual = VisualTestContext::from_window(window.into(), cx);
    visual.simulate_a11y_activation();
    let first = visual
        .a11y_tree()
        .expect("a tree once accessibility is active");
    let (save, role) = node(&first, "Save").expect("the button is in the tree");
    assert_eq!(role, Role::Button);
    let (panel, _) = node(&first, "Panel").expect("the cached view's group");
    assert_eq!(parent_of(&first, save), Some(panel));

    window
        .update(cx, |root, window, cx| {
            let focus = root.panel.read(cx).focus.clone();
            window.focus(&focus, cx);
        })
        .unwrap();
    cx.run_until_parked();

    for generation in 1..=2 {
        // The click below hovers the button, which re-renders the panel.
        let rendered = renders.get();
        // Re-render only the root; the panel is reused from the cache.
        window
            .update(cx, |root, _, cx| {
                root.generation = generation;
                cx.notify();
            })
            .unwrap();
        cx.run_until_parked();
        assert_eq!(
            renders.get(),
            rendered,
            "the panel must come from the cache"
        );

        let tree = visual.a11y_tree().unwrap();
        assert!(node(&tree, &format!("Generation {generation}")).is_some());
        assert_eq!(node(&tree, "Save"), Some((save, Role::Button)));
        assert_eq!(node(&tree, "Panel").map(|(id, _)| id), Some(panel));
        assert_eq!(parent_of(&tree, save), Some(panel));
        assert!(
            parent_of(&tree, panel).is_some(),
            "the group stays attached"
        );
        assert_eq!(tree.focus, save, "focus inside the reused view is kept");

        // The default Click action presses at the node's bounds.
        visual.simulate_a11y_action(ActionRequest {
            action: Action::Click,
            target_tree: TreeId::ROOT,
            target_node: save,
            data: None,
        });
        assert_eq!(clicks.get(), generation, "the reused button still works");
    }
}
