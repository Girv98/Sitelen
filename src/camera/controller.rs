use winit::{
    dpi::PhysicalPosition,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent}, 
    window::Window,
};

use super::OrbitCamera;

#[derive(Debug)]
pub struct CameraController {
    pub rotate_speed: f32,
    pub zoom_delta: f32,
    is_drag: bool,
    last_mouse_pos: Option<PhysicalPosition<f64>>,
}

impl CameraController {
    pub fn new(rotate_speed: f32, zoom_delta: f32) -> Self {
        Self {
            rotate_speed,
            zoom_delta,
            is_drag: false,
            last_mouse_pos: None,
        }
    }

    pub fn process_events(&mut self, event: &WindowEvent, window: &Window, camera: &mut OrbitCamera) {
        match event {
            WindowEvent::MouseInput { state, button: MouseButton::Middle, .. } => {
                self.is_drag = *state == ElementState::Pressed
            },
            WindowEvent::CursorMoved { position, .. } => {
                match self.last_mouse_pos {
                    Some(prev_pos) => {
                        let delta_x = position.x - prev_pos.x;
                        let delta_y = position.y - prev_pos.y;

                        self.last_mouse_pos = Some(*position);

                        if self.is_drag {
                            camera.add_yaw(-delta_x as f32 * self.rotate_speed);
                            camera.add_pitch(delta_y as f32 * self.rotate_speed);
                            window.request_redraw();
                        }
                    },
                    None => self.last_mouse_pos = Some(*position),
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let scroll_amount = match delta {
                    // A mouse line is about 1 px.
                    MouseScrollDelta::LineDelta(_, scroll) => *scroll,
                    MouseScrollDelta::PixelDelta(PhysicalPosition { y: scroll, .. }) => {
                        *scroll as f32
                    }
                };

                if scroll_amount.is_sign_positive() {
                    camera.add_distance(-self.zoom_delta);
                } else {
                    camera.add_distance(self.zoom_delta);
                }

                window.request_redraw();
            }
            _ => {}
        }
    }
}
