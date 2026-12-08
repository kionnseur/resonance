use std::borrow::Cow;

use wgpu::{Device, ShaderModule, ShaderModuleDescriptor, ShaderSource};

pub(crate) const MESH_SHADER_SOURCE: &str = include_str!("shaders/mesh.wgsl");

pub(crate) fn create_mesh_shader(device: &Device) -> ShaderModule {
    device.create_shader_module(ShaderModuleDescriptor {
        label: Some("Resonance Mesh Shader"),

        source: ShaderSource::Wgsl(Cow::Borrowed(MESH_SHADER_SOURCE)),
    })
}

pub(crate) fn skin_shader_source() -> String {
    [
        MESH_SHADER_SOURCE,
        include_str!("shaders/skinning_common.wgsl"),
        include_str!("shaders/skinning.wgsl"),
    ]
    .join("\n")
}

pub(crate) fn create_skin_shader(device: &Device) -> ShaderModule {
    device.create_shader_module(ShaderModuleDescriptor {
        label: Some("Resonance Skin Shader"),
        source: ShaderSource::Wgsl(Cow::Owned(skin_shader_source())),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::ShadowUniform;
    use crate::lighting::LightingUniform;
    use crate::material::MaterialUniform;
    use crate::uniform::TransformUniform;
    use naga::ShaderStage;
    use naga::front::wgsl;
    use naga::valid::{Capabilities, ValidationFlags, Validator};

    use std::mem::{offset_of, size_of};

    fn parse_mesh_shader() -> naga::Module {
        wgsl::parse_str(MESH_SHADER_SOURCE)
            .unwrap_or_else(|error| panic!("{}", error.emit_to_string(MESH_SHADER_SOURCE,),))
    }

    fn assert_uniform_layout(
        module: &naga::Module,
        variable_name: &str,
        group: u32,
        expected_size: usize,
        expected_fields: &[(&str, usize)],
    ) {
        let variable = module
            .global_variables
            .iter()
            .find_map(|(_, variable)| {
                if variable.name.as_deref() == Some(variable_name) {
                    Some(variable)
                } else {
                    None
                }
            })
            .expect("Missing shader uniform");

        assert_eq!(variable.space, naga::AddressSpace::Uniform,);

        let binding = variable.binding.as_ref().expect("Missing uniform binding");

        assert_eq!(binding.group, group);
        assert_eq!(binding.binding, 0);

        let naga::TypeInner::Struct { members, span } = &module.types[variable.ty].inner else {
            panic!("Expected a uniform structure");
        };

        assert_eq!(
            *span as usize, expected_size,
            "Incorrect size for {variable_name}"
        );

        assert_eq!(
            members.len(),
            expected_fields.len(),
            "Incorrect field count for {variable_name}"
        );

        for &(name, offset) in expected_fields {
            let member = members
                .iter()
                .find(|member| member.name.as_deref() == Some(name))
                .expect("Missing uniform field");

            assert_eq!(
                member.offset as usize, offset,
                "Incorrect offset for {variable_name}.{name}"
            );
        }
    }
    #[test]
    fn mesh_shader_is_valid_wgsl() {
        let module = parse_mesh_shader();

        let mut validator = Validator::new(ValidationFlags::all(), Capabilities::default());

        validator
            .validate(&module)
            .expect("Mesh shader validation failed");
    }

    #[test]
    fn mesh_shader_has_vertex_entry_point() {
        let module = parse_mesh_shader();

        assert!(
            module
                .entry_points
                .iter()
                .any(|entry| { entry.name == "vs_main" && entry.stage == ShaderStage::Vertex }),
        );
    }

    #[test]
    fn mesh_shader_has_fragment_entry_point() {
        let module = parse_mesh_shader();

        assert!(
            module
                .entry_points
                .iter()
                .any(|entry| { entry.name == "fs_main" && entry.stage == ShaderStage::Fragment }),
        );
    }

    #[test]
    fn vertex_shader_outputs_a_position() {
        let module = parse_mesh_shader();

        let entry = module
            .entry_points
            .iter()
            .find(|entry| entry.name == "vs_main" && entry.stage == ShaderStage::Vertex)
            .expect("Missing vertex shader");

        let result = entry
            .function
            .result
            .as_ref()
            .expect("Missing vertex shader output");

        let naga::TypeInner::Struct { members, .. } = &module.types[result.ty].inner else {
            panic!("Vertex shader must return a structure");
        };

        assert!(members.iter().any(|member| {
            matches!(
                member.binding.as_ref(),
                Some(naga::Binding::BuiltIn(naga::BuiltIn::Position { .. }))
            )
        }));
    }

    #[test]
    fn vertex_shader_outputs_color_at_location_zero() {
        let module = parse_mesh_shader();

        let entry = module
            .entry_points
            .iter()
            .find(|entry| entry.name == "vs_main" && entry.stage == ShaderStage::Vertex)
            .expect("Missing vertex shader");

        let result = entry
            .function
            .result
            .as_ref()
            .expect("Missing vertex shader output");

        let naga::TypeInner::Struct { members, .. } = &module.types[result.ty].inner else {
            panic!("Vertex shader must return a structure");
        };

        assert!(members.iter().any(|member| {
            member.name.as_deref() == Some("color")
                && matches!(
                    member.binding.as_ref(),
                    Some(naga::Binding::Location { location: 0, .. })
                )
        }));
    }

    #[test]
    fn fragment_shader_uses_expected_interface() {
        let module = parse_mesh_shader();

        let entry = module
            .entry_points
            .iter()
            .find(|entry| entry.name == "fs_main" && entry.stage == ShaderStage::Fragment)
            .expect("Missing fragment shader");

        let arguments = &entry.function.arguments;

        let expected_inputs = [
            ("color", 0),
            ("normal", 1),
            ("world_position", 2),
            ("uv", 3),
        ];

        assert_eq!(arguments.len(), expected_inputs.len());

        for (name, location) in expected_inputs {
            let input = arguments
                .iter()
                .find(|argument| argument.name.as_deref() == Some(name))
                .expect("Missing fragment shader input");

            assert!(
                matches!(
                    input.binding.as_ref(),
                    Some(naga::Binding::Location {
                        location: actual_location,
                        ..
                    }) if *actual_location == location
                ),
                "Incorrect fragment shader location for {name}",
            );
        }

        let result = entry
            .function
            .result
            .as_ref()
            .expect("Missing fragment shader output");

        assert!(
            matches!(
                result.binding.as_ref(),
                Some(naga::Binding::Location { location: 0, .. })
            ),
            "Fragment output must use color target 0",
        );
    }
    #[test]
    fn vertex_shader_has_expected_inputs() {
        let module = parse_mesh_shader();

        let entry = module
            .entry_points
            .iter()
            .find(|entry| entry.name == "vs_main" && entry.stage == ShaderStage::Vertex)
            .expect("Missing vertex shader");

        let arguments = &entry.function.arguments;

        assert_eq!(arguments.len(), 1, "Expected a VertexInput structure",);

        let input = &arguments[0];

        let naga::TypeInner::Struct { members, .. } = &module.types[input.ty].inner else {
            panic!("Vertex input must be a structure");
        };

        let expected_attributes = [("position", 0), ("color", 1), ("normal", 2), ("uv", 3)];
        assert_eq!(members.len(), expected_attributes.len(),);

        for (name, location) in expected_attributes {
            let member = members
                .iter()
                .find(|member| member.name.as_deref() == Some(name))
                .expect("Missing vertex attribute");

            assert!(
                matches!(
                    member.binding.as_ref(),
                    Some(naga::Binding::Location {
                        location: actual_location,
                        ..
                    }) if *actual_location == location
                ),
                "Incorrect shader location for {name}",
            );
        }
    }

    #[test]
    fn shader_has_transform_uniform_binding() {
        let module = parse_mesh_shader();

        assert_uniform_layout(
            &module,
            "uniforms",
            0,
            size_of::<TransformUniform>(),
            &[
                ("transform", offset_of!(TransformUniform, transform)),
                ("normal_matrix", offset_of!(TransformUniform, normal_matrix)),
                ("model", offset_of!(TransformUniform, model)),
            ],
        );
    }

    #[test]
    fn shader_has_lighting_uniform_binding() {
        let module = parse_mesh_shader();

        assert_uniform_layout(
            &module,
            "lighting",
            1,
            size_of::<LightingUniform>(),
            &[
                ("ambient_color", offset_of!(LightingUniform, ambient_color)),
                (
                    "ambient_intensity",
                    offset_of!(LightingUniform, ambient_intensity),
                ),
                (
                    "directional_color",
                    offset_of!(LightingUniform, directional_color),
                ),
                (
                    "directional_intensity",
                    offset_of!(LightingUniform, directional_intensity),
                ),
                (
                    "directional_direction",
                    offset_of!(LightingUniform, directional_direction),
                ),
                (
                    "direction_padding",
                    offset_of!(LightingUniform, direction_padding),
                ),
                (
                    "camera_position",
                    offset_of!(LightingUniform, camera_position),
                ),
                (
                    "camera_padding",
                    offset_of!(LightingUniform, camera_padding),
                ),
            ],
        );
    }
    #[test]
    fn shader_has_material_uniform_binding() {
        let module = parse_mesh_shader();

        assert_uniform_layout(
            &module,
            "material",
            2,
            size_of::<MaterialUniform>(),
            &[
                ("base_color", offset_of!(MaterialUniform, base_color)),
                (
                    "specular_strength",
                    offset_of!(MaterialUniform, specular_strength),
                ),
                (
                    "specular_color",
                    offset_of!(MaterialUniform, specular_color),
                ),
                ("shininess", offset_of!(MaterialUniform, shininess)),
                ("shading_model", offset_of!(MaterialUniform, shading_model)),
                ("toon_levels", offset_of!(MaterialUniform, toon_levels)),
                ("rim_strength", offset_of!(MaterialUniform, rim_strength)),
                ("rim_power", offset_of!(MaterialUniform, rim_power)),
            ],
        );
    }

    #[test]
    fn shader_has_base_color_texture_binding() {
        let module = parse_mesh_shader();

        let texture = module
            .global_variables
            .iter()
            .find_map(|(_, variable)| {
                (variable.name.as_deref() == Some("base_color_texture")).then_some(variable)
            })
            .expect("Missing base color texture");

        let binding = texture.binding.as_ref().expect("Missing texture binding");

        assert_eq!(binding.group, 2);
        assert_eq!(binding.binding, 1);

        assert_eq!(texture.space, naga::AddressSpace::Handle,);

        assert!(matches!(
            &module.types[texture.ty].inner,
            naga::TypeInner::Image {
                dim: naga::ImageDimension::D2,
                arrayed: false,
                class: naga::ImageClass::Sampled {
                    kind: naga::ScalarKind::Float,
                    multi: false,
                },
            }
        ));
    }

    #[test]
    fn shader_has_base_color_sampler_binding() {
        let module = parse_mesh_shader();

        let sampler = module
            .global_variables
            .iter()
            .find_map(|(_, variable)| {
                (variable.name.as_deref() == Some("base_color_sampler")).then_some(variable)
            })
            .expect("Missing base color sampler");

        let binding = sampler.binding.as_ref().expect("Missing sampler binding");

        assert_eq!(binding.group, 2);
        assert_eq!(binding.binding, 2);

        assert_eq!(sampler.space, naga::AddressSpace::Handle,);

        assert!(matches!(
            &module.types[sampler.ty].inner,
            naga::TypeInner::Sampler { comparison: false }
        ));
    }

    #[test]
    fn mesh_shader_uses_exactly_nine_resource_bindings() {
        let module = parse_mesh_shader();

        let mut actual: Vec<_> = module
            .global_variables
            .iter()
            .filter_map(|(_, variable)| {
                variable
                    .binding
                    .as_ref()
                    .map(|binding| (binding.group, binding.binding))
            })
            .collect();

        actual.sort_unstable();

        assert_eq!(
            actual,
            [
                (0, 0),
                (0, 1),
                (1, 0),
                (2, 0),
                (2, 1),
                (2, 2),
                (3, 0),
                (3, 1),
                (3, 2),
            ],
        );
        let fields = [
            (
                "view_projection",
                offset_of!(ShadowUniform, view_projection),
            ),
            ("enabled", offset_of!(ShadowUniform, enabled)),
            ("receiver_bias", offset_of!(ShadowUniform, receiver_bias)),
            ("filter_mode", offset_of!(ShadowUniform, filter)),
            ("padding", offset_of!(ShadowUniform, padding)),
        ];
        assert_uniform_layout(&module, "shadow", 3, size_of::<ShadowUniform>(), &fields);
        let depth_module = wgsl::parse_str(crate::shadow_pipeline::SHADOW_SHADER_SOURCE)
            .expect("Invalid shadow shader");
        Validator::new(ValidationFlags::all(), Capabilities::default())
            .validate(&depth_module)
            .expect("Shadow shader validation failed");
        assert_uniform_layout(
            &depth_module,
            "shadow",
            0,
            size_of::<ShadowUniform>(),
            &fields,
        );
    }

    #[test]
    fn shadow_skin_shader_matches_transform_and_palette_contract() {
        let source = crate::shadow_pipeline::skinned_shadow_shader_source();
        let module = wgsl::parse_str(&source)
            .unwrap_or_else(|error| panic!("{}", error.emit_to_string(&source)));
        Validator::new(ValidationFlags::all(), Capabilities::default())
            .validate(&module)
            .expect("Skinned shadow shader validation failed");
        assert_eq!(module.entry_points.len(), 1);
        assert_eq!(module.entry_points[0].name, "vs_shadow_skinned");
        assert_eq!(module.entry_points[0].stage, ShaderStage::Vertex);
        assert_uniform_layout(
            &module,
            "shadow",
            0,
            size_of::<ShadowUniform>(),
            &[
                (
                    "view_projection",
                    offset_of!(ShadowUniform, view_projection),
                ),
                ("enabled", offset_of!(ShadowUniform, enabled)),
                ("receiver_bias", offset_of!(ShadowUniform, receiver_bias)),
                ("filter_mode", offset_of!(ShadowUniform, filter)),
                ("padding", offset_of!(ShadowUniform, padding)),
            ],
        );
        assert_uniform_layout(
            &module,
            "shadow_skin_transform",
            1,
            size_of::<TransformUniform>(),
            &[
                ("transform", offset_of!(TransformUniform, transform)),
                ("normal_matrix", offset_of!(TransformUniform, normal_matrix)),
                ("model", offset_of!(TransformUniform, model)),
            ],
        );
        let palette = module
            .global_variables
            .iter()
            .find_map(|(_, variable)| {
                (variable.name.as_deref() == Some("skin_palette")).then_some(variable)
            })
            .unwrap();
        let binding = palette.binding.as_ref().unwrap();
        assert_eq!((binding.group, binding.binding), (1, 2));
        assert_eq!(
            palette.space,
            naga::AddressSpace::Storage {
                access: naga::StorageAccess::LOAD
            }
        );
        let naga::TypeInner::Array { stride, .. } = &module.types[palette.ty].inner else {
            panic!("Expected a joint palette array");
        };
        assert_eq!(*stride, 64);
    }
}
