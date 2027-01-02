use crate::input::touch::{Gesture, SLOP};
use crate::window::App;
use std::time::Instant;
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, Touch, TouchPhase};

impl App {
    pub(in crate::window) fn on_touch(&mut self, touch: Touch) {
        self.on_touch_at(touch.id, touch.phase, touch.location, Instant::now());
    }

    pub(in crate::window) fn on_touch_at(
        &mut self,
        finger: u64,
        phase: TouchPhase,
        location: PhysicalPosition<f64>,
        now: Instant,
    ) {
        let slop = SLOP * self.scale;
        let gesture = self.mouse.touch.contact(finger, phase, location, slop, now);
        if phase == TouchPhase::Started && self.momentum.is_coasting() {
            self.stop_momentum();
            self.mouse.touch.quiet();
        }
        match gesture {
            Some(Gesture::Tap(at)) => self.touch_click(at, MouseButton::Left),
            Some(Gesture::LongPress(at)) => self.touch_click(at, MouseButton::Right),
            Some(Gesture::Scroll {
                phase,
                origin,
                delta,
            }) => {
                let momentum = self.options.scroll_momentum;
                let place = self.mouse.pointer.position_of(origin, self.geometry.get());
                let delta = MouseScrollDelta::PixelDelta(delta);
                self.scroll(delta, phase, now, momentum, Some(place));
            },
            Some(Gesture::Drag {
                phase,
                origin,
                location,
            }) => match phase {
                TouchPhase::Started => {
                    self.mouse.pointer.lend();
                    self.move_pointer(origin);
                    self.on_mouse_input(MouseButton::Left, ElementState::Pressed);
                    self.move_pointer(location);
                },
                TouchPhase::Moved => self.move_pointer(location),
                TouchPhase::Ended => {
                    self.move_pointer(location);
                    self.on_mouse_input(MouseButton::Left, ElementState::Released);
                    self.take_pointer_back();
                },
                TouchPhase::Cancelled => {
                    self.on_mouse_input(MouseButton::Left, ElementState::Released);
                    self.take_pointer_back();
                },
            },
            None => {},
        }
    }

    fn touch_click(&mut self, at: PhysicalPosition<f64>, button: MouseButton) {
        self.mouse.pointer.lend();
        self.move_pointer(at);
        self.on_mouse_input(button, ElementState::Pressed);
        self.on_mouse_input(button, ElementState::Released);
        self.take_pointer_back();
    }

    fn take_pointer_back(&mut self) {
        if self.mouse.pointer.take_back() {
            self.refresh_hover();
            self.refresh_pointer();
        }
    }
}
