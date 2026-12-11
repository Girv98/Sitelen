use std::{borrow::Cow, sync::Arc};

// NOTE: This file is a *bit* more than graphics at this point
// TODO: factor out document stuff

use glam::{DQuat, DVec3, Vec2, Vec3};
use wgpu::util::DeviceExt;
use winit::{
    dpi::{PhysicalPosition, PhysicalSize}, 
    event::WindowEvent, 
    event_loop::EventLoopProxy, 
    keyboard::KeyCode, window::Window
};

use crate::{
    camera::{Camera, CameraUniform, OrbitCamera, controller::CameraController, orbit::{MAX_ALTITUDE, MIN_ALTITUDE}}, 
    geo::{self, Document, GLOBE_RADIUS, GeoPoint, Node, NodeKind, Path},
    light::LightUniform, 
    lines::{LineInstance, LineRenderer}, 
    markers::{MarkerInstance, MarkerRenderer}, 
    texture::Texture, 
};

/// The number of samples taken when using multisample anti-aliasing.
/// Valid values are `1` (no MSAA) or `4`.
// #[cfg(feature = "msaa")]
// const MSAA_SAMPLE_COUNT: u32 = 4;
// #[cfg(not(feature = "msaa"))]
const MSAA_SAMPLE_COUNT: u32 = 1;

/// Maximum angle between arc samples (0.25 degrees). 
// TODO: decrease this, sampling needs optimising to allow smaller steps
const ARC_STEP: f64 = 0.25 * std::f64::consts::PI / 180.0;

// TODO: User colour pick
const LINE_COLOUR: [f32; 3] = [0.2, 0.8, 1.0];
const PREVIEW_COLOUR: [f32; 3] = [0.75, 0.92, 1.0];
const HANDLE_COLOUR: [f32; 3] = [0.55, 0.9, 0.55];
const HIGHLIGHT_CLOSE_COLOUR: [f32; 3] = [0.3, 1.0, 0.4];

const DRAG_THRESHOLD_PX: f32 = 4.0;
const HIT_RADIUS_PX: f32 = 10.0;

#[derive(Debug, Clone, Copy)]
struct DragState {
    start: PhysicalPosition<f32>,
    active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    Select,
    Pen,
    // Pencil
    // Shape Tool - couldn't beat GIMP to it
    // ...
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Selection {
    path_index: usize,
    node_index: usize
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HitKind {
    Anchor(Selection),
    InHandle(Selection),
    OutHandle(Selection)
}

#[derive(Debug, Clone, Copy)]
enum DragEditKind {
    Anchor { 
        sel: Selection, // the path that is being edited
        start: Node,    // node at beginning of drag
        grab: DVec3     // initial grab point
    },
    HandleIn(Selection),
    HandleOut(Selection),
}


fn create_camera(size: PhysicalSize<u32>) -> (OrbitCamera, CameraController, CameraUniform) {
    let mut camera = OrbitCamera::new(
        15.0,
        0.0,
        -std::f32::consts::FRAC_PI_2,
        Vec3::new(0.0, 0.0, 0.0),
        size.width as f32 / size.height as f32,
    );
    camera.bounds.min_distance = Some(GLOBE_RADIUS + MIN_ALTITUDE);
    camera.bounds.max_distance = Some(GLOBE_RADIUS + MAX_ALTITUDE);
    let camera_controller = CameraController::new(0.002, 1.15);

    let mut camera_uniform = CameraUniform::default();
    camera_uniform.update_view_proj(&camera);

    (camera, camera_controller, camera_uniform)
}

fn create_camera_bind_group(device: &wgpu::Device, camera_uniform: &CameraUniform) -> (wgpu::BindGroup, wgpu::BindGroupLayout, wgpu::Buffer) {
    let camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Camera Buffer"),
        contents: bytemuck::cast_slice(&[*camera_uniform]),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });


    let camera_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
                label: Some("camera_bind_group_layout"),
            });

    let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        layout: &camera_bind_group_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: camera_buffer.as_entire_binding(),
        }],
        label: Some("camera_bind_group"),
    });

    (camera_bind_group, camera_bind_group_layout, camera_buffer)

}

fn create_light(device: &wgpu::Device) -> (wgpu::BindGroup, wgpu::BindGroupLayout, wgpu::Buffer, LightUniform) {
    let light_uniform = LightUniform {
        position: [2.0, 6.0, 4.0, 1.0],
        colour: [1.0, 1.0, 1.0, 0.1],
    };
    let light_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Light VB"),
        contents: bytemuck::cast_slice(&[light_uniform]),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let light_bind_group_layout =
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
            label: None,
        }
    );
    let light_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        layout: &light_bind_group_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: light_buffer.as_entire_binding(),
        }],
        label: None,
    });

    (light_bind_group, light_bind_group_layout, light_buffer, light_uniform)
}

fn create_texture(device: &wgpu::Device, queue: &wgpu::Queue, surface_config: &wgpu::SurfaceConfiguration) -> (wgpu::TextureView, wgpu::BindGroup, wgpu::BindGroupLayout, Texture) {
    // let diffuse_bytes = include_bytes!("assets/test.png");
    let diffuse_texture = Texture::from_bytes(device, queue, /*&[],*/ "grid.png").unwrap();

    let texture_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            multisampled: false,
                            view_dimension: wgpu::TextureViewDimension::D2,
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
                label: Some("texture_bind_group_layout"),
            });

    let diffuse_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        layout: &texture_bind_group_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&diffuse_texture.view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&diffuse_texture.sampler),
            },
        ],
        label: Some("diffuse_bind_group"),
    });

    let depth_texture_view = Texture::create_depth_texture(
        device,
        surface_config,
        MSAA_SAMPLE_COUNT,
        "depth_texture",
    );

    (depth_texture_view, diffuse_bind_group, texture_bind_group_layout, diffuse_texture)

}

// fn create_verts(device: &Device) -> (Buffer, Buffer, u32) {
//     let (vertices, indices) = crate::sphere::get_sphere_vertices(10.0);

//     let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
//         label: Some("Vertex Buffer"),
//         contents: bytemuck::cast_slice(&vertices),
//         usage: wgpu::BufferUsages::VERTEX,
//     });

//     let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
//         label: Some("Index Buffer"),
//         contents: bytemuck::cast_slice(&indices),
//         usage: wgpu::BufferUsages::INDEX,
//     });
//     let num_indices = indices.len() as u32;

//     (vertex_buffer, index_buffer, num_indices)
// }

pub async fn create_graphics(window: Arc<Window>, proxy: EventLoopProxy<Graphics>) {
    let instance = wgpu::Instance::default();
    let surface = instance.create_surface(Arc::clone(&window)).unwrap();
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::default(),
            force_fallback_adapter: false,
            compatible_surface: Some(&surface),
            apply_limit_buckets: false, 
        })
        .await
        .expect("Could not get an adapter (GPU).");

    // println!("{:?}", adapter.get_info().backend);
    let supported_features = adapter.features();
    let wanted_features = wgpu::Features::POLYGON_MODE_LINE;

    let (device, queue) = adapter
        .request_device(
            &wgpu::DeviceDescriptor {
                label: None,
                // Specifies the required features by the device request. Fails if the adapter can't provide them.
                // required_features: wgpu::Features::empty(),
                required_features: supported_features & wanted_features,
                required_limits: wgpu::Limits::downlevel_webgl2_defaults()
                    .using_resolution(adapter.limits()),
                memory_hints: wgpu::MemoryHints::Performance,
                trace: wgpu::Trace::Off,
                experimental_features: wgpu::ExperimentalFeatures::disabled(),
                default_queue: wgpu::wgt::QueueDescriptor { label: None },
            }
        )
        .await
        .expect("Failed to get device");

    // Get physical pixel dimensiosn inside the window
    let size = window.inner_size();
    // Make the dimensions at least size 1, otherwise wgpu would panic
    let width = size.width.max(1);
    let height = size.height.max(1);

    let surface_config = surface.get_default_config(&adapter, width, height).unwrap();
    surface.configure(&device, &surface_config);

    // Get textures
    let (depth_texture_view, diffuse_bind_group, texture_bind_group_layout, diffuse_texture) = create_texture(&device, &queue, &surface_config);

    // Get camera
    let (camera, camera_controller, camera_uniform) = create_camera(size);
    let (camera_bind_group,camera_bind_group_layout, camera_buffer) = create_camera_bind_group(&device, &camera_uniform);

    // Get light
    let (light_bind_group, light_bind_group_layout, light_buffer, light_uniform) = create_light(&device);


    let render_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Render Pipeline Layout"),
        bind_group_layouts: &[
            Some(&texture_bind_group_layout),
            Some(&camera_bind_group_layout),
            Some(&light_bind_group_layout),
        ],
        immediate_size: 0,
    });

    let multisampled_framebuffer = Texture::create_multisampled_framebuffer(
        &device,
        &surface_config,
        MSAA_SAMPLE_COUNT,
        "multisampled_framebuffer",
    );

    let render_pipeline = create_pipeline(&device, render_pipeline_layout,surface_config.format);

    // let (vertex_buffer, index_buffer, num_indices) = create_verts(&device);

    let markers = MarkerRenderer::new(
        &device,
        &camera_bind_group_layout,
        surface_config.format,
        MSAA_SAMPLE_COUNT,
        surface_config.width,
        surface_config.height,
        6.0 * window.scale_factor() as f32,
    );

    let lines = LineRenderer::new(
        &device,
        &camera_bind_group_layout,
        surface_config.format,
        MSAA_SAMPLE_COUNT,
        surface_config.width,
        surface_config.height,
        3.0 * window.scale_factor() as f32,
    );

    let preview = LineRenderer::new(
        &device,
        &camera_bind_group_layout,
        surface_config.format,
        MSAA_SAMPLE_COUNT,
        surface_config.width,
        surface_config.height,
        3.0 * window.scale_factor() as f32,
    );

    let handle_lines = LineRenderer::new(
        &device, 
        &camera_bind_group_layout, 
        surface_config.format, 
        MSAA_SAMPLE_COUNT,
        surface_config.width, 
        surface_config.height, 
        3.0 * window.scale_factor() as f32,
    );
    let handle_markers = MarkerRenderer::new(
        &device, 
        &camera_bind_group_layout, 
        surface_config.format, 
        MSAA_SAMPLE_COUNT,
        surface_config.width, 
        surface_config.height, 
        6.0 * window.scale_factor() as f32,
    );

    let gfx = Graphics {
        window: window.clone(),
        instance,
        cursor_pos: PhysicalPosition::new(0.0, 0.0),
        surface,
        surface_config,
        adapter,
        device,
        queue,
        render_pipeline,

        // vertex_buffer,
        // index_buffer,
        // num_indices,

        multisampled_framebuffer,
        depth_texture_view,
        diffuse_texture,
        diffuse_bind_group,

        camera,
        camera_buffer,
        camera_bind_group,
        camera_controller,
        camera_uniform,

        light_uniform,
        light_buffer,
        light_bind_group,

        document: Document::default(),
        markers,
        lines,
        preview,
        cursor_inside: false,

        drag: None,
        handle_lines,
        handle_markers,

        tool: Tool::Select,
        selection: None,
        edit: None,
        alt_down: false,
        hover_close: false,
    };

    let _ = proxy.send_event(gfx);
}

fn create_pipeline(device: &wgpu::Device, layout: wgpu::PipelineLayout, swap_chain_format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Globe Shader"),
        source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(include_str!("shaders/globe.wgsl"))),
    });

    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Globe Pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            targets: &[Some(swap_chain_format.into())],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: MSAA_SAMPLE_COUNT,
            ..Default::default()
        },
        multiview_mask: None,
        cache: None,
    })
}

#[derive(Debug)]
pub struct Graphics {
    window: Arc<Window>,
    instance: wgpu::Instance,
    cursor_pos: PhysicalPosition<f32>,
    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    render_pipeline: wgpu::RenderPipeline,
    // Triangles
    // vertex_buffer: Buffer,
    // index_buffer: Buffer,
    // num_indices: u32,
    // Texture Stuff
    multisampled_framebuffer: wgpu::TextureView,
    depth_texture_view: wgpu::TextureView,
    diffuse_texture: Texture,
    diffuse_bind_group: wgpu::BindGroup,
    // Camera Stuff
    camera: OrbitCamera,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    camera_controller: CameraController,
    camera_uniform: CameraUniform,
    // Lighting Stuff
    light_uniform: LightUniform,
    light_buffer: wgpu::Buffer,
    light_bind_group: wgpu::BindGroup,
    // Doc Stuff
    document: Document,
    markers: MarkerRenderer,
    lines: LineRenderer,
    preview: LineRenderer,
    cursor_inside: bool, // Cursor inside window
    
    drag: Option<DragState>,
    handle_lines: LineRenderer,
    handle_markers: MarkerRenderer,

    tool: Tool,
    selection: Option<Selection>,
    edit: Option<DragEditKind>,
    alt_down: bool,
    hover_close: bool,
}

impl Graphics {
    /// Resizes the renderer and adjusts the camera aspect.
    pub fn resize(&mut self, new_size: PhysicalSize<u32>) {
        self.surface_config.width = new_size.width.max(1);
        self.surface_config.height = new_size.height.max(1);

        self.depth_texture_view = Texture::create_depth_texture(
            &self.device,
            &self.surface_config,
            MSAA_SAMPLE_COUNT,
            "depth_texture",
        );
        self.multisampled_framebuffer = Texture::create_multisampled_framebuffer(
            &self.device,
            &self.surface_config,
            MSAA_SAMPLE_COUNT,
            "multisampled_framebuffer",
        );

        self.surface.configure(&self.device, &self.surface_config);

        self.lines.resize(&self.queue, self.surface_config.width, self.surface_config.height);
        self.preview.resize(&self.queue, self.surface_config.width, self.surface_config.height);
        self.handle_lines.resize(&self.queue, self.surface_config.width, self.surface_config.height);
        self.handle_markers.resize(&self.queue, self.surface_config.width, self.surface_config.height);
        self.markers.resize(&self.queue, self.surface_config.width, self.surface_config.height);

        self.camera.aspect = self.surface_config.width as f32 / self.surface_config.height as f32;

        self.window.request_redraw();
    }

    /// Updates the state.
    pub fn update(&mut self) {
        self.camera_uniform.update_view_proj(&self.camera);
        self.queue.write_buffer(
            &self.camera_buffer,
            0,
            bytemuck::cast_slice(&[self.camera_uniform]),
        );

        // Update the light so that it is transformed with the camera
        self.light_uniform.position = [
            self.camera_uniform.view_position[0],
            self.camera_uniform.view_position[1],
            self.camera_uniform.view_position[2],
            1.0,
        ];
        self.queue.write_buffer(
            &self.light_buffer,
            0,
            bytemuck::cast_slice(&[self.light_uniform]),
        );

        let hover = self.closing_target();
        if hover != self.hover_close {
            self.hover_close = hover;
            self.rebuild_markers();
        }
        self.rebuild_preview();
    }

    pub fn update_cursor_position(&mut self, pos: PhysicalPosition<f64>) {
        self.cursor_pos = pos.cast();
        self.cursor_inside = true;
        if self.edit.is_some() {
            self.edit_drag();
        } else if let Some(mut drag) = self.drag {
            let dx = self.cursor_pos.x - drag.start.x;
            let dy = self.cursor_pos.y - drag.start.y;
            let threshold = DRAG_THRESHOLD_PX * self.window.scale_factor() as f32;
            if !drag.active && dx * dx + dy * dy > threshold * threshold {
                drag.active = true;
                self.drag = Some(drag);
            }
            if drag.active {
                self.drag_handle();
            }
        }
        self.window.request_redraw();
    }

    fn node(&self, sel: Selection) -> Option<&Node> {
        self.document.paths.get(sel.path_index)?.nodes.get(sel.node_index)
    }

    fn node_mut(&mut self, sel: Selection) -> Option<&mut Node> {
        self.document.paths.get_mut(sel.path_index)?.nodes.get_mut(sel.node_index)
    }

    /// Returns the globe point under the cursor, if any.
    pub fn pick_globe(&self) -> Option<GeoPoint> {
        let ray = self.camera.ray_from_pixel(
            self.cursor_pos.x,
            self.cursor_pos.y,
            self.surface_config.width as f32,
            self.surface_config.height as f32,
        );
        geo::ray_sphere(&ray, GLOBE_RADIUS).map(GeoPoint::from_surface_point)
    }

    /// Gets 2d screen coordinate of 3d world position
    fn to_screen(&self, point: DVec3) -> Option<Vec2> {
        if point.dot(self.camera.eye.as_dvec3()) <= GLOBE_RADIUS as f64 { return None }
        
        let clip = self.camera.build_view_projection_matrix().as_dmat4() * (point * GLOBE_RADIUS as f64).extend(1.0);
        if clip.w <= 0.0 { return None }

        Some(Vec2::new(
            ((clip.x / clip.w * 0.5 + 0.5) * self.surface_config.width  as f64) as f32,
            ((0.5 - clip.y / clip.w * 0.5) * self.surface_config.height as f64) as f32,
        ))
    }

    /// Gets the closest valid target within 10px to the cursor 
    fn get_nearest<I: IntoIterator<Item=(DVec3, HitKind)>>(&self, candidates: I) -> Option<HitKind> {
        let cursor = self.cursor_pos();
        let radius = self.hit_radius();

        candidates.into_iter()
            .filter_map(|(point, hit)| self.to_screen(point).map(|s| (s.distance(cursor), hit)))
            .filter(|(dist, _)| *dist <= radius)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, hit)| hit)
    }

    fn test_for_hit(&self) -> Option<HitKind> {
        // Check for active handles first 
        if let Some(sel) = self.selection && let Some(node) = self.node(sel) {
            let handles = [
                (node.in_handle.length()  > 1e-9).then(|| (node.control_in(),  HitKind::InHandle(sel))),
                (node.out_handle.length() > 1e-9).then(|| (node.control_out(), HitKind::OutHandle(sel))),
            ].into_iter().flatten();

            if let Some(hit) = self.get_nearest(handles) { return Some(hit) }
        }
        // else get anchors
        let anchors = self.document.paths.iter().enumerate().flat_map(|(path_index, path)| {
            path.nodes.iter().enumerate().map(move |(node_index, node)| {
                (node.anchor.0, HitKind::Anchor(Selection { path_index, node_index }))
            })
        });

        self.get_nearest(anchors)
    }

    fn select_press(&mut self) {
        self.edit = None;
        match self.test_for_hit() {
            Some(HitKind::Anchor(sel)) => {
                self.selection = Some(sel);
                // Allows converting Corner Nodes to Symmetric 
                // TODO: This isn't how inkscape handles this
                if self.alt_down {
                    if let Some(node) = self.node_mut(sel) {
                        node.kind = NodeKind::Symmetric;
                        node.in_handle = DVec3::ZERO;
                        node.out_handle = DVec3::ZERO;
                    }
                    self.edit = Some(DragEditKind::HandleOut(sel));
                } else if let Some(node) = self.node(sel) {
                    let grab = self.pick_globe().map_or(node.anchor.0, |g| g.0);
                    self.edit = Some(DragEditKind::Anchor { sel, start: *node, grab });
                }
            }
            Some(HitKind::InHandle(sel))  => self.edit = Some(DragEditKind::HandleIn(sel)),
            Some(HitKind::OutHandle(sel)) => self.edit = Some(DragEditKind::HandleOut(sel)),
            None => self.selection = None,
        }
        self.refresh();
    }

    fn edit_drag(&mut self) {
        let Some(edit) = self.edit else { return };
        let Some(cursor) = self.pick_globe() else { return };
        match edit {
            DragEditKind::Anchor { sel, start, grab } => {
                let quat = DQuat::from_rotation_arc(grab, cursor.0);
                if let Some(node) = self.node_mut(sel) {
                    node.anchor = GeoPoint((quat * start.anchor.0).normalize());
                    node.in_handle  = quat * start.in_handle;
                    node.out_handle = quat * start.out_handle;
                }
            }
            DragEditKind::HandleOut(sel) => {
                if let Some(node) = self.node_mut(sel) {
                    node.set_out_handle(GeoPoint::log_map(node.anchor.0, cursor.0));
                }
            }
            DragEditKind::HandleIn(sel) => {
                if let Some(node) = self.node_mut(sel) {
                    node.set_in_handle(GeoPoint::log_map(node.anchor.0, cursor.0));
                }
            }
        }
        self.refresh();
    }

    fn delete_selected(&mut self) {
        if let Some(sel) = self.selection && let Some(path) = self.document.paths.get_mut(sel.path_index) {
            if sel.node_index < path.nodes.len() {
                self.selection = None;
                path.nodes.remove(sel.node_index);
            } else {
                debug_assert!(false, "Selection node_index {} out of bounds", sel.node_index);
            }
        }
        self.edit = None;
        self.refresh();
    }

    fn set_tool(&mut self, tool: Tool) {
        self.drag = None; self.edit = None;
        
        self.tool = tool;
        if tool != Tool::Select { self.selection = None; }
        
        self.window.set_title(match tool {
            Tool::Pen => "Sitelen - Pen",
            Tool::Select => "Sitelen - Select",
        });
        self.refresh();
    }

    pub fn key_pressed(&mut self, code: KeyCode) {
        match code {
            KeyCode::KeyP => self.set_tool(Tool::Pen),
            KeyCode::KeyV => self.set_tool(Tool::Select),
            KeyCode::Enter  | KeyCode::NumpadEnter => self.finish_path(),
            KeyCode::Delete | KeyCode::Backspace   => self.delete_selected(),
            _ => {}
        }
    }

    pub fn set_alt(&mut self, down: bool) {
        self.alt_down = down;
    }

    pub fn left_press(&mut self) {
        match self.tool {
            Tool::Select => self.select_press(),
            Tool::Pen => if self.closing_target() {
                self.close_path();
            } else if let Some(p) = self.pick_globe() {
                self.document.add_point(p);
                self.drag = Some(DragState { start: self.cursor_pos, active: false });
                self.refresh();
            }
        }
    }

    pub fn left_release(&mut self) {
        self.drag = None;
        self.edit = None;
        self.refresh();
    }

    fn dragging_handle(&self) -> bool {
        self.drag.is_some_and(|d| d.active)
    }

    fn drag_handle(&mut self) {
        let Some(cursor) = self.pick_globe() else { return };
        if let Some(node) = self.document.last_node_mut() {
            node.kind = NodeKind::Symmetric;
            node.set_out_handle(GeoPoint::log_map(node.anchor.0, cursor.0));
        }
        self.refresh();
    }

    pub fn finish_path(&mut self) {
        self.drag = None;
        self.document.finish_path();
        self.refresh();
    }

    pub fn draw(&mut self) {
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => frame,
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => return, // Skip frame
            wgpu::CurrentSurfaceTexture::Suboptimal(_) |
            wgpu::CurrentSurfaceTexture::Outdated |
            wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.device, &self.surface_config);
                return;
            }
            wgpu::CurrentSurfaceTexture::Validation => todo!(),
        };

        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("Render Encoder") });

        let rpass_view = if MSAA_SAMPLE_COUNT == 1 {
            &view
        } else {
            &self.multisampled_framebuffer
        };

        {
            let mut r_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Render Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: rpass_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.1, g: 0.2, b: 0.3, a: 1.0 }),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None, // TODO
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_texture_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            r_pass.set_pipeline(&self.render_pipeline);
            r_pass.set_bind_group(0, &self.diffuse_bind_group, &[]);
            r_pass.set_bind_group(1, &self.camera_bind_group, &[]);
            r_pass.set_bind_group(2, &self.light_bind_group, &[]);
            r_pass.draw(0..3, 0..1);

            self.lines.draw(&mut r_pass, &self.camera_bind_group);
            self.preview.draw(&mut r_pass, &self.camera_bind_group);
            self.handle_lines.draw(&mut r_pass, &self.camera_bind_group);
            self.handle_markers.draw(&mut r_pass, &self.camera_bind_group);
            self.markers.draw(&mut r_pass, &self.camera_bind_group);

        } // `r_pass` dropped here

        self.queue.submit([encoder.finish()]);
        self.queue.present(frame);
    }

    fn refresh(&mut self) {
        self.rebuild_lines();
        self.rebuild_markers();
        self.rebuild_handles();
        self.rebuild_preview();
        self.window.request_redraw();
    }

    fn highlighted(&self) -> Option<Selection> {
        match self.tool {
            Tool::Select => self.selection,
            Tool::Pen => {
                let path_index = self.document.paths.len().checked_sub(1)?;
                let node_index = self.document.paths[path_index].nodes.len().checked_sub(1)?;
                Some(Selection { path_index, node_index })
            }
        }
    }

    fn handle_node(&self) -> Option<Node> {
        match self.tool {
            Tool::Select => self.selection.and_then(|s| self.node(s).copied()),
            Tool::Pen => self.document.last_node().copied(),
        }
    }

    fn rebuild_markers(&mut self) {
        let highlighted = self.highlighted();
        let last_path = self.document.paths.len().saturating_sub(1);

        let mut instances = Vec::new();
        for (path_index, path) in self.document.paths.iter().enumerate() {
            for (node_index, node) in path.nodes.iter().enumerate() {

                instances.push(MarkerInstance {
                    position: node.anchor.as_world(GLOBE_RADIUS).to_array(),
                    // TODO: Change colour based on fill colour
                    colour: if self.hover_close && path_index == last_path && node_index == 0 {
                        HIGHLIGHT_CLOSE_COLOUR
                    } else if highlighted == Some(Selection { path_index, node_index }) { 
                        [1.0, 0.55, 0.1]
                    } else {
                        [1.0, 1.0, 1.0]
                    },
                });
            }
        }
        self.markers.set_instances(&self.device, &self.queue, &instances);
    }

    fn rebuild_lines(&mut self) {
        let mut instances = Vec::new();
        for path in &self.document.paths {
            let [r, g, b, _] = path.style.stroke;
            Self::push_polyline(&mut instances, &path.sample(ARC_STEP), geo::srgb_to_linear([r, g, b]));
        }
        self.lines.set_instances(&self.device, &self.queue, &instances);
    }

    fn rebuild_handles(&mut self) {
        let mut lines = Vec::new();
        let mut dots = Vec::new();
        if let Some(node) = self.handle_node() {
            for (h, control) in [(node.in_handle, node.control_in()), (node.out_handle, node.control_out())] {
                if h.length() < 1e-9 { continue }
                Self::push_arc(&mut lines, &node.anchor, &GeoPoint(control), HANDLE_COLOUR);
                dots.push(MarkerInstance {
                    position: (control * GLOBE_RADIUS as f64).as_vec3().to_array(),
                    colour: HANDLE_COLOUR,
                });
            }
        }
        self.handle_lines.set_instances(&self.device, &self.queue, &lines);
        self.handle_markers.set_instances(&self.device, &self.queue, &dots);
    }

    fn rebuild_preview(&mut self) {
        let mut instances = Vec::new();
        if self.tool == Tool::Pen && self.cursor_inside && !self.dragging_handle() && let (Some(node), Some(cursor)) = (self.document.last_node().copied(), self.pick_globe()) {
            let first_node = match self.hover_close {
                true => self.document.paths.last().and_then(|path: &Path| path.nodes.first()).copied(),
                false => None,
            };

            let points = match first_node {
                Some(f) => [node.anchor.0, node.control_out(), f.control_in(), f.anchor.0],
                None => [node.anchor.0, node.control_out(), cursor.0, cursor.0],
            };
            
            Self::push_polyline(&mut instances, &Path::sample_cubic(points, ARC_STEP), PREVIEW_COLOUR);
        }
        self.preview.set_instances(&self.device, &self.queue, &instances);
    }

    fn push_polyline(out: &mut Vec<LineInstance>, samples: &[DVec3], colour: [f32; 3]) {
        for window in samples.windows(2) {
            out.push(LineInstance {
                a: (window[0] * GLOBE_RADIUS as f64).as_vec3().to_array(),
                b: (window[1] * GLOBE_RADIUS as f64).as_vec3().to_array(),
                colour,
            });
        }
    }

    fn push_arc(out: &mut Vec<LineInstance>, a: &GeoPoint, b: &GeoPoint, colour: [f32; 3]) {
        let samples = a.arc(b, ARC_STEP);
        Self::push_polyline(out, &samples, colour);
    }

    pub fn cursor_left(&mut self) {
        self.cursor_inside = false;
        self.window.request_redraw();
    }

    pub fn process_camera_event(&mut self,  event: &WindowEvent) {
        self.camera_controller.process_events(event, &self.window, &mut self.camera);
    }

    /// Check if pen is hovering over first node in the path and is closeable
    fn closing_target(&self) -> bool {
        if self.tool != Tool::Pen || !self.cursor_inside { return false }

        let Some(path) = self.document.paths.last() else { return false };

        if path.closed || path.nodes.len() < 3 { return false }

        self.to_screen(path.nodes[0].anchor.0).is_some_and(|s| s.distance(self.cursor_pos()) <= self.hit_radius())
    }

    fn close_path(&mut self) {
        if let Some(path) = self.document.paths.last_mut() {
            path.closed = true;
        }
        self.drag = None;
        self.hover_close = false;
        self.document.finish_path();
        self.refresh();
    }

    pub fn cursor_pos(&self) -> Vec2 {
        Vec2::new(self.cursor_pos.x, self.cursor_pos.y)
    }

    pub fn hit_radius(&self) -> f32 {
        HIT_RADIUS_PX * self.window.scale_factor() as f32
    }
}