//! Choosing the tags of a channel or a video.

use super::{manage::TextField, *};
use channel_shelf_core::{Scope, Tag, feed::fold};
use gpui_kit::{
    assets::IconName,
    component::{Selectable as _, Sizable as _, form::v_form, h_flex, v_flex},
};

struct EditTags {
    state: State,
    target: TagTarget,
    title: SharedString,
    chosen: Vec<String>,
    input: TextField,
    busy: bool,
    error: Option<SharedString>,
    dialog: Option<DialogId>,
}

pub(super) fn edit(
    state: &State,
    target: TagTarget,
    title: &str,
    current: &[String],
    window: &mut Window,
    cx: &mut App,
) {
    let lang = Lang::get(cx);
    let view = cx.new(|cx| EditTags {
        state: state.clone(),
        target,
        title: title.to_owned().into(),
        chosen: current.to_vec(),
        input: TextField::new(
            "",
            lang.tag_placeholder(),
            |view: &mut EditTags| view.error = None,
            window,
            cx,
        ),
        busy: false,
        error: None,
        dialog: None,
    });
    let id = show(view.clone(), 440., window, cx);
    view.update(cx, |view, cx| {
        view.dialog = Some(id);
        // Left alone, the dialog would focus the first chip's remove button.
        view.focus_input(window, cx);
    });
}

/// A name as it will be stored: without the `#` people put in front, and with
/// plain single spaces.
fn clean(name: &str) -> String {
    name.trim_start_matches(|c: char| c == '#' || c.is_whitespace())
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn position(names: &[String], name: &str) -> Option<usize> {
    let key = fold(name);
    names.iter().position(|other| fold(other) == key)
}

/// Adds the comma separated names in `text` that are not chosen yet, spelled like
/// the existing tag when there is one.
fn merge(chosen: &mut Vec<String>, text: &str, known: &[Tag]) {
    for name in text.split(',').map(clean) {
        if name.is_empty() || position(chosen, &name).is_some() {
            continue;
        }
        let key = fold(&name);
        let existing = known.iter().find(|tag| fold(&tag.name) == key);
        chosen.push(existing.map_or(name, |tag| tag.name.clone()));
    }
}

/// What the existing tags are filtered by: the name still being typed, folded.
fn typing(text: &str) -> String {
    fold(&clean(text.rsplit(',').next().unwrap_or_default()))
}

/// `text` without the name still being typed.
fn without_typing(text: &str) -> String {
    text.rfind(',')
        .map(|comma| format!("{} ", &text[..=comma]))
        .unwrap_or_default()
}

impl EditTags {
    fn focus_input(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.input
            .input
            .update(cx, |input, cx| input.focus(window, cx));
    }

    fn set_input(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.input
            .input
            .update(cx, |input, cx| input.set_value(text, window, cx));
    }

    fn toggle(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        match position(&self.chosen, name) {
            Some(index) => {
                self.chosen.remove(index);
            }
            None => self.chosen.push(name.to_owned()),
        }
        // The half typed name only served to find this tag; saving would
        // otherwise create it as a tag of its own.
        let text = self.input.value(cx);
        if !typing(&text).is_empty() {
            self.set_input(without_typing(&text), window, cx);
        }
        self.error = None;
        cx.notify();
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        cx.notify();
        let mut names = self.chosen.clone();
        // Text not yet turned into a chip must not be lost.
        merge(&mut names, &self.input.value(cx), &self.state.read(cx).tags);
        let target = self.target.clone();
        let state = self.state.clone();
        run(
            &self.state,
            move |store, _| {
                store.set_tags(&target, &names)?;
                store.tags()
            },
            move |view: &mut EditTags, result, window, cx| {
                view.busy = false;
                match result {
                    Ok(tags) => {
                        state.update(cx, |state, cx| {
                            // The feed on screen may belong to a tag that lost
                            // its last use and is gone.
                            if let Scope::Tag(shown) = state.query.scope
                                && !tags.iter().any(|tag| tag.id == shown)
                            {
                                state.update_query(|query| query.scope = Scope::All, cx);
                            }
                        });
                        if let Some(id) = view.dialog {
                            window.close_dialog_by_id(id, cx);
                        }
                    }
                    Err(error) => view.error = Some(error_text(&error, cx).into()),
                }
                cx.notify();
            },
            window,
            cx,
        );
    }

    fn chips(&self, lang: Lang, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let chips = self
            .chosen
            .iter()
            .enumerate()
            .map(|(index, name)| {
                let label = lang.remove_tag(name);
                let removed = name.clone();
                h_flex()
                    .max_w_full()
                    .gap_1()
                    .pl_2()
                    .pr_1()
                    .py_0p5()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().secondary)
                    .text_color(cx.theme().secondary_foreground)
                    .text_sm()
                    .child(div().min_w_0().truncate().child(name.clone()))
                    .child(
                        Button::new(("remove-tag", index))
                            .ghost()
                            .xsmall()
                            .icon(IconName::X)
                            .accessibility_label(label.clone())
                            .tooltip(label)
                            .on_click(cx.listener(move |view, _, window, cx| {
                                view.toggle(&removed, window, cx);
                                // The focused button is about to disappear.
                                view.focus_input(window, cx);
                            })),
                    )
            })
            .collect::<Vec<_>>();
        div()
            .id("chosen-tags")
            .max_h(px(120.))
            .overflow_y_scroll()
            .child(h_flex().flex_wrap().gap_2().children(chips))
    }

    /// The existing tags that match what is being typed, to add or remove.
    fn choices(&self, tags: &[Tag], cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let typed = typing(&self.input.value(cx));
        let choices = tags
            .iter()
            .filter(|tag| fold(&tag.name).contains(&typed))
            .map(|tag| {
                let name = tag.name.clone();
                let chosen = position(&self.chosen, &tag.name).is_some();
                Button::new(("tag", tag.id as u64))
                    .outline()
                    .small()
                    .label(tag.name.clone())
                    .selected(chosen)
                    .toggled(chosen)
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.toggle(&name, window, cx);
                    }))
            })
            .collect::<Vec<_>>();
        div()
            .id("tags-in-use")
            .max_h(px(140.))
            .overflow_y_scroll()
            .child(h_flex().flex_wrap().gap_2().p_1().children(choices))
    }
}

impl Modal for EditTags {
    fn heading(&self, lang: Lang) -> SharedString {
        lang.edit_tags_title().into()
    }

    fn footer(&mut self, cx: &mut Context<Self>) -> DialogFooter {
        let lang = Lang::get(cx);
        DialogFooter::new()
            .child(cancel_button(lang.cancel()))
            .child(
                // Unlike Enter, the button saves even while there is text.
                submit_button(lang.save(), self.busy, cx)
                    .on_click(cx.listener(|view, _, window, cx| view.save(window, cx))),
            )
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input.value(cx);
        if text.is_empty() {
            self.save(window, cx);
            return;
        }
        merge(&mut self.chosen, &text, &self.state.read(cx).tags);
        self.set_input(String::new(), window, cx);
        self.error = None;
        cx.notify();
    }
}

impl Render for EditTags {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = Lang::get(cx);
        let tags = self.state.read(cx).tags.clone();
        v_flex()
            .gap_3()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .line_clamp(2)
                    .text_ellipsis()
                    .child(self.title.clone()),
            )
            .map(|this| {
                if self.chosen.is_empty() {
                    this.child(hint(lang.no_tags_yet(), cx))
                } else {
                    this.child(self.chips(lang, cx))
                }
            })
            .child(v_form().child(self.input.render(lang.tag_input_label())))
            .child(hint(lang.tag_hint(), cx))
            .when(!tags.is_empty(), |this| {
                this.child(hint(lang.tags_in_use(), cx))
                    .child(self.choices(&tags, cx))
            })
            .children(self.error.clone().map(|error| error_line(error, cx)))
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: GPUI Kit exports a `test` attribute of its own.
    use super::{Tag, clean, merge, typing, without_typing};

    fn tag(name: &str) -> Tag {
        Tag {
            id: 1,
            name: name.into(),
            channels: 1,
            videos: 0,
        }
    }

    #[test]
    fn names_lose_the_hash_and_spare_spaces() {
        assert_eq!(clean("  # #Ciencia   ficción "), "Ciencia ficción");
        assert_eq!(clean("C#"), "C#");
        assert_eq!(clean(" # "), "");
    }

    #[test]
    fn commas_separate_tags_and_empty_ones_are_skipped() {
        let mut chosen = Vec::new();
        merge(&mut chosen, "rust, #tutorial,, # ,", &[]);
        assert_eq!(chosen, ["rust", "tutorial"]);
    }

    #[test]
    fn a_name_differing_in_case_or_accents_is_the_same_tag() {
        let mut chosen = vec!["Música".to_owned()];
        merge(&mut chosen, "MUSICA, rust, Rust", &[tag("Rust")]);
        assert_eq!(chosen, ["Música", "Rust"]);
    }

    #[test]
    fn only_the_name_after_the_last_comma_is_being_typed() {
        assert_eq!(typing("rust, #Fícc"), "ficc");
        assert_eq!(typing("rust,"), "");
        assert_eq!(without_typing("rust, go, fi"), "rust, go, ");
        assert_eq!(without_typing("fi"), "");
    }
}
