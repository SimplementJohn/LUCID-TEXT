//! Moving about in something larger than its view: a diagram, a picture, the pages of a file.

use gpui_kit::{prelude::*, *};
use ui_kit::theme;

use crate::route::{P, Rect};

const ZOOM: std::ops::RangeInclusive<f32> = 0.02..=16.;
/// Around everything, in its own pixels.
const MARGIN: f32 = 24.;

/// What is in view while nobody has moved it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fit {
    Whole,
    /// From the top, as wide as the view.
    Width,
}

pub struct Stage {
    /// Around everything there is.
    place: Rect,
    fit: Fit,
    pub zoom: f32,
    /// The point in the corner of the view.
    pub corner: P,
    /// It follows the size of the window.
    pub fits: bool,
    pub view: Bounds<Pixels>,
    dragged: Option<Point<Pixels>>,
}

impl Stage {
    pub fn new(fit: Fit) -> Self {
        Self {
            place: Rect::default(),
            fit,
            zoom: 1.,
            corner: P::default(),
            fits: true,
            view: Bounds::default(),
            dragged: None,
        }
    }

    /// Other things to show. The user stays where they are, unless nobody has moved it.
    pub fn set_place(&mut self, place: Rect) {
        self.place = place;
        self.fit_again();
    }

    pub fn set_view(&mut self, view: Bounds<Pixels>) {
        if self.view != view {
            self.view = view;
            self.fit_again();
        }
    }

    pub fn fit(&mut self) {
        self.fits = true;
        self.fit_again();
    }

    fn fit_again(&mut self) {
        let (width, height) = (f32::from(self.view.size.width), f32::from(self.view.size.height));
        if !self.fits || width <= 0. || height <= 0. {
            return;
        }
        let place = self.place;
        let across = width / (place.w + 2. * MARGIN);
        let zoom = match self.fit {
            Fit::Whole => across.min(height / (place.h + 2. * MARGIN)),
            Fit::Width => across,
        };
        self.zoom = zoom.clamp(*ZOOM.start(), if self.fit == Fit::Width { 1.5 } else { 1. });
        let center = place.center();
        self.corner = P::new(
            center.x - width / self.zoom / 2.,
            match self.fit {
                Fit::Whole => center.y - height / self.zoom / 2.,
                // Another width leaves the user at the same line.
                Fit::Width => self.down(self.corner.y),
            },
        );
    }

    /// Of pages: not above the first one, and not below the last one.
    fn down(&self, y: f32) -> f32 {
        let (first, last) = (self.place.y - MARGIN, self.place.bottom() + MARGIN);
        y.min(last - f32::from(self.view.size.height) / self.zoom).max(first)
    }

    /// The point under `at` stays there.
    pub fn zoom_by(&mut self, factor: f32, at: Point<Pixels>) {
        let zoom = (self.zoom * factor).clamp(*ZOOM.start(), *ZOOM.end());
        let within = at - self.view.origin;
        let moved = 1. / self.zoom - 1. / zoom;
        self.zoom = zoom;
        self.fits = false;
        self.move_to(self.corner + P::new(f32::from(within.x) * moved, f32::from(within.y) * moved));
    }

    /// Some of it always stays in view.
    pub fn move_to(&mut self, corner: P) {
        if self.fit == Fit::Width {
            // They go on following the size of the window while somebody reads.
            if !self.fits {
                self.corner.x = self.across(corner.x);
            }
            self.corner.y = self.down(corner.y);
            return;
        }
        let place = self.place;
        let size = self.view.size.map(|side| f32::from(side) / self.zoom);
        let some = 60. / self.zoom;
        self.corner = P::new(
            self.across(corner.x),
            corner.y.clamp(
                place.y - (size.height - some).max(0.),
                (place.bottom() - some).max(place.y),
            ),
        );
        self.fits = false;
    }

    fn across(&self, x: f32) -> f32 {
        let (wide, some) = (f32::from(self.view.size.width) / self.zoom, 60. / self.zoom);
        let place = self.place;
        x.clamp(place.x - (wide - some).max(0.), (place.right() - some).max(place.x))
    }

    pub fn move_by(&mut self, across: f32, down: f32) {
        self.move_to(self.corner + P::new(across / self.zoom, down / self.zoom));
    }

    /// The arrows, and those that zoom. `false`: the key is for somebody else.
    pub fn key(&mut self, key: &str) -> bool {
        let center = self.view.center();
        match key {
            "left" => self.move_by(-60., 0.),
            "right" => self.move_by(60., 0.),
            "up" => self.move_by(0., -60.),
            "down" => self.move_by(0., 60.),
            "+" | "=" => self.zoom_by(1.25, center),
            "-" => self.zoom_by(0.8, center),
            "0" => self.fit(),
            "1" => self.zoom_by(1. / self.zoom, center),
            _ => return false,
        }
        true
    }

    /// `zooms`: also without Ctrl.
    pub fn wheel(&mut self, event: &ScrollEvent, zooms: bool) {
        let moved = event.delta.pixel_delta(px(40.));
        let (mut side, mut down) = (f32::from(moved.x), f32::from(moved.y));
        if event.modifiers.control || (zooms && !event.modifiers.shift) {
            return self.zoom_by((down / 300.).clamp(-1., 1.).exp(), event.position);
        }
        if event.modifiers.shift && side == 0. {
            (side, down) = (down, 0.);
        }
        self.move_by(-side, -down);
    }

    pub fn press(&mut self, at: Point<Pixels>) {
        self.dragged = Some(at);
    }

    pub fn release(&mut self) {
        self.dragged = None;
    }

    pub fn is_dragged(&self) -> bool {
        self.dragged.is_some()
    }

    /// `true`: it moved.
    pub fn drag(&mut self, event: &MouseMoveEvent) -> bool {
        // The button may have been let go outside of the window.
        if !matches!(event.pressed_button, Some(MouseButton::Left | MouseButton::Middle)) {
            self.dragged = None;
        }
        let Some(last) = self.dragged else { return false };
        let moved = last - event.position;
        self.dragged = Some(event.position);
        self.move_by(moved.x.into(), moved.y.into());
        true
    }

    /// What is in view, in its own pixels.
    pub fn seen(&self) -> Rect {
        Rect {
            x: self.corner.x,
            y: self.corner.y,
            w: f32::from(self.view.size.width) / self.zoom,
            h: f32::from(self.view.size.height) / self.zoom,
        }
    }

    /// Moves as little as it takes to have this in view.
    pub fn reveal(&mut self, place: Rect) {
        let seen = self.seen();
        let is_there = place.y > seen.y + place.h && place.bottom() + place.h < seen.bottom();
        let is_across = place.x > seen.x && place.right() < seen.right();
        if !is_there || !is_across {
            let left = if is_across { seen.x } else { place.x - seen.w * 0.3 };
            let top = if is_there { seen.y } else { place.y - seen.h * 0.3 };
            self.move_to(P::new(left, top));
        }
    }

    /// The line of the page that counts as the one in view: a third from the top, but the ends when nothing is behind them. A last page
    /// that is short never comes to the middle.
    pub fn reading(&self) -> f32 {
        let (seen, place) = (self.seen(), self.place);
        if seen.y <= place.y {
            place.y
        } else if seen.bottom() >= place.bottom() {
            place.bottom()
        } else {
            seen.y + seen.h / 3.
        }
    }

    pub fn on_screen(&self, place: Rect) -> Bounds<Pixels> {
        let at = |from: Pixels, away: f32| from + px(away * self.zoom);
        Bounds::new(
            point(
                at(self.view.origin.x, place.x - self.corner.x),
                at(self.view.origin.y, place.y - self.corner.y),
            ),
            size(px(place.w * self.zoom), px(place.h * self.zoom)),
        )
    }
}

/// Of the strip above the view.
pub fn button(id: &'static str, text: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .flex_none()
        .min_w(px(24.))
        .h(px(22.))
        .px(px(7.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .cursor_pointer()
        .hover(|button| button.bg(theme::button_hover()))
        .child(text.into())
}
