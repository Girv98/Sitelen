use std::sync::Arc;

use crate::graphics::{create_graphics, Graphics};

use winit::{
    application::ApplicationHandler, 
    dpi::{PhysicalPosition, PhysicalSize}, 
    event::{ElementState, KeyEvent, MouseButton, WindowEvent}, 
    event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy}, 
    keyboard::{KeyCode, PhysicalKey}, 
    window::{Window, WindowId}
};

enum State {
    Ready(Box<Graphics>),
    Init(Option<EventLoopProxy<Graphics>>),
}

pub struct App {
    state: State,
}

impl App {
    pub fn new(event_loop: &EventLoop<Graphics>) -> Self {
        Self {
            state: State::Init(Some(event_loop.create_proxy())),
        }
    }

    fn draw(&mut self) {
        if let State::Ready(gfx) = &mut self.state {
            gfx.draw();
        }
    }

    fn resized(&mut self, size: PhysicalSize<u32>) {
        if let State::Ready(gfx) = &mut self.state {
            gfx.resize(size);
        }
    }

    fn update(&mut self) {
        if let State::Ready(gfx) = &mut self.state {
            gfx.update();
        }
    }

    fn process_camera_event(&mut self, event: &WindowEvent) {
        if let State::Ready(gfx) = &mut self.state {
            gfx.process_camera_event(event);
        }
    }

    fn update_cursor_position(&mut self, pos: PhysicalPosition<f64>) {
        if let State::Ready(gfx) = &mut self.state {
            gfx.update_cursor_position(pos);
        }
    }

    fn left_press(&mut self) {
        if let State::Ready(gfx) = &mut self.state {
            gfx.left_press();
        }
    }
    fn left_release(&mut self) {
        if let State::Ready(gfx) = &mut self.state {
            gfx.left_release();
        }
    }

    fn cursor_left(&mut self) {
        if let State::Ready(gfx) = &mut self.state {
            gfx.cursor_left();
        }
    }

    fn set_alt(&mut self, down: bool) {
        if let State::Ready(gfx) = &mut self.state {
            gfx.set_alt(down);
        }
    }

    fn key_pressed(&mut self, code: KeyCode) {
        if let State::Ready(gfx) = &mut self.state {
            gfx.key_pressed(code);
        }
    }
}



impl ApplicationHandler<Graphics> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if let State::Init(proxy) = &mut self.state && let Some(proxy) = proxy.take() {
            let win_attr = Window::default_attributes().with_title("Sitelen");

            let window = Arc::new(
                event_loop
                    .create_window(win_attr)
                    .expect("create window err."),
            );

            pollster::block_on(create_graphics(window, proxy));
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _window_id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),

            WindowEvent::Resized(size) => self.resized(size),
            WindowEvent::RedrawRequested => {
                self.update();
                self.draw();
            },
            WindowEvent::CursorMoved { device_id: _, position } => {
                self.update_cursor_position(position);
            }
            WindowEvent::KeyboardInput { 
                event: KeyEvent {
                    state: ElementState::Pressed,
                    physical_key: PhysicalKey::Code(code),
                    repeat: false,
                    ..
                },
                .. 
            } => match code {
                KeyCode::Escape => event_loop.exit(),
                code => self.key_pressed(code),
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => match state {
                ElementState::Pressed => self.left_press(),
                ElementState::Released => self.left_release(),
            },
            WindowEvent::CursorLeft { .. } => self.cursor_left(),
            WindowEvent::ModifiersChanged(m) => self.set_alt(m.state().alt_key()),
            _ => {}
        }

        self.process_camera_event(&event)
    }

    // fn device_event(
    //         &mut self,
    //         _event_loop: &ActiveEventLoop,
    //         _device_id: winit::event::DeviceId,
    //         event: winit::event::DeviceEvent,
    //     ) {
    //     self.process_camera_event(&event);
    // }

    fn user_event(&mut self, _event_loop: &winit::event_loop::ActiveEventLoop, event: Graphics) {
        self.state = State::Ready(Box::new(event));
    }
}