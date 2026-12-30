// Only the bundled GPUI code is compiled. No workspace or user-supplied shaders.
use naga::{
    back::spv,
    proc::BoundsCheckPolicy::Restrict,
    valid::{Capabilities, ValidationFlags, Validator},
};
use std::{env, fmt::Write, fs, path::PathBuf};

fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let mut source = String::from("enable dual_source_blending;\n");
    for file in ["shaders", "shaders_storage", "shaders_subpixel"] {
        let name = format!("src/{file}.wgsl");
        println!("cargo:rerun-if-changed={name}");
        source.push_str(&fs::read_to_string(name).unwrap());
    }
    let module = naga::front::wgsl::parse_str(&source).expect("GPUI WGSL");
    let info = Validator::new(ValidationFlags::all(), Capabilities::DUAL_SOURCE_BLENDING)
        .validate(&module)
        .expect("valid GPUI shaders");
    // wgpu-hal Vulkan uses a negative viewport, not the OpenGL Y flip. GPUI
    // uses consecutive bindings and no external textures or binding arrays.
    let mut opts = spv::Options {
        flags: spv::WriterFlags::LABEL_VARYINGS | spv::WriterFlags::FORCE_POINT_SIZE,
        bounds_check_policies: naga::proc::BoundsCheckPolicies {
            index: Restrict,
            buffer: Restrict,
            image_load: Restrict,
            binding_array: Restrict,
        },
        fake_missing_bindings: false,
        ..Default::default()
    };
    for (_, variable) in module.global_variables.iter() {
        if let Some(b) = variable.binding {
            opts.binding_map.insert(
                b,
                spv::BindingInfo {
                    descriptor_set: b.group,
                    binding: b.binding,
                    binding_array_size: None,
                    external_texture: false,
                },
            );
        }
    }
    let mut generated = String::from("match entry {\n");
    for e in module.entry_points.iter() {
        let name = &e.name;
        assert!(name.starts_with("vs_") || name.starts_with("fs_"));
        let stage = spv::PipelineOptions {
            shader_stage: e.stage,
            entry_point: name.clone(),
        };
        let (module, info) = naga::back::pipeline_constants::process_overrides(
            &module,
            &info,
            Some((e.stage, name)),
            &Default::default(),
        )
        .expect("specialize GPUI stage");
        let words = spv::write_vec(&module, &info, &opts, Some(&stage)).expect("compile SPIR-V");
        let bytes = words
            .iter()
            .flat_map(|w| w.to_le_bytes())
            .collect::<Vec<_>>();
        fs::write(out.join(format!("{name}.spv")), bytes).unwrap();
        writeln!(
            generated,
            "{name:?} => wgpu::include_spirv_source!(concat!(env!(\"OUT_DIR\"), \"/{name}.spv\")),"
        )
        .unwrap();
    }
    generated.push_str("_ => unreachable!(\"unknown GPUI entry point\")\n}");
    fs::write(out.join("stages.rs"), generated).unwrap();
}
