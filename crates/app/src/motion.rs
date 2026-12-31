//! The app's few motion pieces, with their timings in one place.
//!
//! All of them honor the system's reduced-motion setting, which `gpui_kit::init`
//! reads into `App::reduce_motion`, and none asks for frames once at rest.

use gpui_kit::{
    base::{Transition, animation::ease_out_cubic, transition},
    *,
};
use std::{
    collections::HashMap,
    hash::Hash,
    time::{Duration, Instant},
};

/// Hover and selection feedback.
pub const FAST: Duration = Duration::from_millis(120);
/// Things appearing: thumbnails, new content, badges.
pub const NORMAL: Duration = Duration::from_millis(180);
/// Things changing height.
pub const REVEAL: Duration = Duration::from_millis(200);

/// How far a hovered thumbnail grows, as a fraction of its size.
const ZOOM: f32 = 0.04;

/// Follows `on` between 0 and 1, easing out. The first call adopts `on` without
/// moving, so only a change the user can see is animated.
pub fn toggle(
    id: impl Into<ElementId>,
    on: bool,
    duration: Duration,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    let target = if on { 1.0 } else { 0.0 };
    transition(id.into(), target, Transition::new(duration), window, cx)
}

/// Eased hover progress, and the listener to pass to `on_hover`.
pub fn hover(
    id: impl Into<ElementId>,
    window: &mut Window,
    cx: &mut App,
) -> (f32, impl Fn(&bool, &mut Window, &mut App) + 'static) {
    let id = id.into();
    let state = window.use_keyed_state(
        ElementId::NamedChild(id.clone().into(), "hovered".into()),
        cx,
        |_, _| false,
    );
    let progress = toggle(id, *state.read(cx), FAST, window, cx);
    let listener = move |hovered: &bool, _: &mut Window, cx: &mut App| {
        state.update(cx, |state, cx| {
            *state = *hovered;
            cx.notify();
        });
    };
    (progress, listener)
}

/// Progress for a `MotionReveal`, or `None` once the content is fully closed and
/// can be left out of the tree. Call it on every render, open or not.
pub fn reveal(
    id: impl Into<ElementId>,
    open: bool,
    window: &mut Window,
    cx: &mut App,
) -> Option<f32> {
    let progress = toggle(id, open, REVEAL, window, cx);
    (open || progress > 0.0).then_some(progress)
}

/// Fades `element` from opacity `from` when it is first shown, and again only
/// when `key` changes. Opacity alone, so layout and hit areas stay put.
pub fn fade_in<E>(key: impl Hash, from: f32, element: E) -> AnimationElement<E>
where
    E: Styled + IntoElement + 'static,
{
    element.with_animation(
        ("fade-in", hash(&key)),
        Animation::new(NORMAL).with_easing(ease_out_cubic),
        move |element, progress| element.opacity(from + (1.0 - from) * progress),
    )
}

/// A cropped image that fades in if the user saw it load, and only that once.
///
/// It fills its `relative` parent and draws nothing until the image is there.
#[derive(IntoElement)]
pub struct Thumbnail<C: ImageCache> {
    cache: Entity<C>,
    source: Resource,
    radius: Pixels,
    zoom: f32,
}

impl<C: ImageCache> Thumbnail<C> {
    pub fn new(cache: Entity<C>, source: Resource) -> Self {
        Self {
            cache,
            source,
            radius: px(0.),
            zoom: 0.0,
        }
    }

    /// Rounds the corners of the box.
    pub fn radius(mut self, radius: Pixels) -> Self {
        self.radius = radius;
        self
    }

    /// Grows the image inside its box; `progress` runs from 0 to 1.
    pub fn zoom(mut self, progress: f32) -> Self {
        self.zoom = progress;
        self
    }
}

impl<C: ImageCache> RenderOnce for Thumbnail<C> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let loaded = self
            .cache
            .update(cx, |cache, cx| cache.load(&self.source, window, cx));
        let key = hash(&self.source);
        let shown = cx.default_global::<Appearances>().0.get(&key).copied();
        let (next, mut opacity) = appear(shown, loaded.is_some(), Instant::now());
        cx.default_global::<Appearances>().0.insert(key, next);
        if cx.reduce_motion() {
            opacity = 1.0;
        }
        let Some(Ok(image)) = loaded else {
            return Empty.into_any_element();
        };
        if opacity < 1.0 {
            window.request_animation_frame();
        }
        let (radius, scale) = (self.radius, 1.0 + ZOOM * self.zoom);
        // Painted by hand: `img` rounds the corners of the image it was given,
        // which a zoomed image has outside the box.
        div()
            .absolute()
            .inset_0()
            .opacity(opacity)
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        window
                            .paint_image(
                                bounds,
                                cover(bounds, image.size(0), scale),
                                Corners::all(radius),
                                image.clone(),
                                0,
                                false,
                            )
                            .ok();
                    },
                )
                .size_full(),
            )
            .into_any_element()
    }
}

/// Where to draw an image so it covers `bounds`, centered, then grown by `scale`.
fn cover(bounds: Bounds<Pixels>, image: Size<DevicePixels>, scale: f32) -> Bounds<Pixels> {
    let (width, height) = (image.width.0.max(1) as f32, image.height.0.max(1) as f32);
    let fit = (f32::from(bounds.size.width) / width).max(f32::from(bounds.size.height) / height);
    let size = size(px(width * fit * scale), px(height * fit * scale));
    Bounds::new(
        point(
            bounds.center().x - size.width / 2.,
            bounds.center().y - size.height / 2.,
        ),
        size,
    )
}

/// Kept for the whole run, so an image evicted and loaded again does not replay.
#[derive(Default)]
struct Appearances(HashMap<u64, Appearance>);

impl Global for Appearances {}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Appearance {
    Loading,
    Fading(Instant),
    Shown,
}

/// The next state of an image and the opacity to draw it with.
fn appear(before: Option<Appearance>, loaded: bool, now: Instant) -> (Appearance, f32) {
    use Appearance::*;
    match before {
        Some(Shown) => (Shown, 1.0),
        None | Some(Loading) if !loaded => (Loading, 0.0),
        // Already cached when first drawn: there is no load to soften.
        None => (Shown, 1.0),
        Some(Loading) => (Fading(now), 0.0),
        Some(Fading(start)) => {
            let progress = now.duration_since(start).as_secs_f32() / NORMAL.as_secs_f32();
            if progress >= 1.0 {
                (Shown, 1.0)
            } else {
                (Fading(start), ease_out_cubic(progress))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that would bring in GPUI's own `test` attribute.
    use super::{Appearance, NORMAL, appear};
    use std::time::Instant;

    #[test]
    fn an_image_fades_once_and_only_after_a_visible_load() {
        let start = Instant::now();
        assert_eq!(appear(None, true, start), (Appearance::Shown, 1.0));

        let (waiting, opacity) = appear(None, false, start);
        assert_eq!((waiting, opacity), (Appearance::Loading, 0.0));
        let (fading, opacity) = appear(Some(waiting), true, start);
        assert_eq!((fading, opacity), (Appearance::Fading(start), 0.0));
        let (_, half) = appear(Some(fading), true, start + NORMAL / 2);
        assert!(half > 0.0 && half < 1.0);
        let (shown, opacity) = appear(Some(fading), true, start + NORMAL);
        assert_eq!((shown, opacity), (Appearance::Shown, 1.0));

        // Evicted and loading again.
        assert_eq!(appear(Some(shown), false, start), (Appearance::Shown, 1.0));
    }
}
