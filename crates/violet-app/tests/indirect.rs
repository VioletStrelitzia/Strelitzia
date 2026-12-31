//! The tuned renderer defers wgpu's validation pipelines. Verify actual
//! output from both kinds of ordinary calls and their indirect equivalents.
#![cfg(target_os = "linux")]

use wgpu::util::{BufferInitDescriptor, DeviceExt};
use wgpu::*;

fn args(device: &Device, values: &[u32]) -> Buffer {
    let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
    device.create_buffer_init(&BufferInitDescriptor {
        label: Some("arguments"),
        contents: &bytes,
        usage: BufferUsages::INDIRECT,
    })
}

const TEST_SHADER: &str = r#"
@vertex fn vs(@builtin(vertex_index) i:u32) -> @builtin(position) vec4f {
    let pos = array(vec2f(-1.,-1.),vec2f(3.,-1.),vec2f(-1.,3.));
    return vec4f(pos[i],0.,1.);
}
@fragment fn fs() -> @location(0) vec4f { return vec4f(1.,0.,0.,1.); }
@group(0) @binding(0) var<storage,read_write> count: atomic<u32>;
@compute @workgroup_size(1) fn cs() { atomicAdd(&count,1u); }
"#;

#[test]
#[ignore = "requires a Vulkan adapter, including Mesa software Vulkan"]
fn direct_then_indirect_draw_and_dispatch() {
    let instance = Instance::new(InstanceDescriptor {
        backends: Backends::VULKAN,
        flags: InstanceFlags::VALIDATION_INDIRECT_CALL,
        ..InstanceDescriptor::new_without_display_handle()
    });
    let adapter = gpui::block_on(instance.request_adapter(&Default::default())).unwrap();
    println!("Vulkan test adapter: {}", adapter.get_info().name);
    let (device, queue) =
        gpui::block_on(adapter.request_device(&DeviceDescriptor::default())).unwrap();
    let module = device.create_shader_module(ShaderModuleDescriptor {
        label: None,
        source: ShaderSource::Wgsl(TEST_SHADER.into()),
    });
    let format = TextureFormat::Rgba8Unorm;
    let size = Extent3d {
        width: 1,
        height: 1,
        depth_or_array_layers: 1,
    };
    let color = device.create_texture(&TextureDescriptor {
        label: None,
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        texture_binding_view_dimension: None,
        format,
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = color.create_view(&Default::default());
    let render = device.create_render_pipeline(&RenderPipelineDescriptor {
        label: None,
        layout: None,
        vertex: VertexState {
            module: &module,
            entry_point: Some("vs"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(FragmentState {
            module: &module,
            entry_point: Some("fs"),
            targets: &[Some(format.into())],
            compilation_options: Default::default(),
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });
    let counter = device.create_buffer(&BufferDescriptor {
        label: None,
        size: 4,
        usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let compute = device.create_compute_pipeline(&ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &module,
        entry_point: Some("cs"),
        compilation_options: Default::default(),
        cache: None,
    });
    let bind = device.create_bind_group(&BindGroupDescriptor {
        label: None,
        layout: &compute.get_bind_group_layout(0),
        entries: &[BindGroupEntry {
            binding: 0,
            resource: counter.as_entire_binding(),
        }],
    });
    for (index, indirect) in [false, true, true].into_iter().enumerate() {
        let params = indirect.then(|| {
            // Both creations request the same validation resources.
            std::thread::scope(|scope| {
                let a = scope.spawn(|| args(&device, &[3, 1, 0, 0]));
                let b = args(&device, &[1, 1, 1]);
                (a.join().unwrap(), b)
            })
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&compute);
            pass.set_bind_group(0, &bind, &[]);
            if let Some((_, args)) = &params {
                pass.dispatch_workgroups_indirect(args, 0);
            } else {
                pass.dispatch_workgroups(1, 1, 1);
            }
        }
        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Clear(Color::BLACK),
                        store: StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&render);
            if let Some((args, _)) = &params {
                pass.draw_indirect(args, 0);
            } else {
                pass.draw(0..3, 0..1);
            }
        }
        let read = device.create_buffer(&BufferDescriptor {
            label: None,
            size: 512,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            color.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &read,
                layout: TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(256),
                    rows_per_image: None,
                },
            },
            size,
        );
        encoder.copy_buffer_to_buffer(&counter, 0, &read, 256, 4);
        queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        read.slice(..)
            .map_async(MapMode::Read, move |r| tx.send(r).unwrap());
        device.poll(PollType::wait_indefinitely()).unwrap();
        rx.recv().unwrap().unwrap();
        let data = read.slice(..).get_mapped_range().unwrap();
        assert_eq!(&data[..4], &[255, 0, 0, 255]);
        let value = u32::from_le_bytes(data[256..260].try_into().unwrap());
        assert_eq!(value, index as u32 + 1);
        drop(data);
        read.unmap();
    }
}

/// The reader stores luminance, not glyph coverage. Exercise all 256 levels
/// and verify the channel expansion in an actual shader (including alpha).
#[test]
#[ignore = "requires a Vulkan adapter, including Mesa software Vulkan"]
fn reader_gray8_samples_are_opaque() {
    let instance = Instance::new(InstanceDescriptor {
        backends: Backends::VULKAN,
        ..InstanceDescriptor::new_without_display_handle()
    });
    let adapter = gpui::block_on(instance.request_adapter(&Default::default())).unwrap();
    println!("Vulkan test adapter: {}", adapter.get_info().name);
    let (device, queue) =
        gpui::block_on(adapter.request_device(&DeviceDescriptor::default())).unwrap();
    let size = Extent3d {
        width: 256,
        height: 1,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&TextureDescriptor {
        label: Some("Luminance"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        texture_binding_view_dimension: None,
        format: TextureFormat::R8Unorm,
        usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let input: Vec<u8> = (0..=255).collect();
    queue.write_texture(
        texture.as_image_copy(),
        &input,
        TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(256),
            rows_per_image: None,
        },
        size,
    );
    let module = device.create_shader_module(ShaderModuleDescriptor {
        label: None,
        source: ShaderSource::Wgsl(
            r#"
        @group(0) @binding(0) var page: texture_2d<f32>;
        @group(0) @binding(1) var<storage,read_write> outPixels: array<u32>;
        @compute @workgroup_size(64) fn expand(@builtin(global_invocation_id) p:vec3u) {
            let g=textureLoad(page,vec2i(p.xy),0).r;
            outPixels[p.x]=pack4x8unorm(vec4f(g,g,g,1.));
        }"#
            .into(),
        ),
    });
    let pipeline = device.create_compute_pipeline(&ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &module,
        entry_point: Some("expand"),
        compilation_options: Default::default(),
        cache: None,
    });
    let output = device.create_buffer(&BufferDescriptor {
        label: None,
        size: 1024,
        usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let read = device.create_buffer(&BufferDescriptor {
        label: None,
        size: 1024,
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let bind = device.create_bind_group(&BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            BindGroupEntry {
                binding: 0,
                resource: BindingResource::TextureView(&texture.create_view(&Default::default())),
            },
            BindGroupEntry {
                binding: 1,
                resource: output.as_entire_binding(),
            },
        ],
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(4, 1, 1);
    }
    encoder.copy_buffer_to_buffer(&output, 0, &read, 0, 1024);
    queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    read.slice(..)
        .map_async(MapMode::Read, move |r| tx.send(r).unwrap());
    device.poll(PollType::wait_indefinitely()).unwrap();
    rx.recv().unwrap().unwrap();
    let data = read.slice(..).get_mapped_range().unwrap();
    assert_eq!(&data[..], violet_reader::pixels::expand(&input));
    drop(data);
    read.unmap();
}
