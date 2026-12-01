use std::borrow::Cow;

use wgpu::{Device, ShaderModule, ShaderModuleDescriptor, ShaderSource};

pub(crate) const TRIANGLE_SHADER_SOURCE: &str = include_str!("shaders/mesh.wgsl");

pub(crate) fn create_triangle_shader(device: &Device) -> ShaderModule {
    device.create_shader_module(ShaderModuleDescriptor {
        label: Some("Resonance Triangle Shader"),

        source: ShaderSource::Wgsl(Cow::Borrowed(TRIANGLE_SHADER_SOURCE)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use naga::ShaderStage;
    use naga::front::wgsl;
    use naga::valid::{Capabilities, ValidationFlags, Validator};

    fn parse_triangle_shader() -> naga::Module {
        wgsl::parse_str(TRIANGLE_SHADER_SOURCE)
            .unwrap_or_else(|error| panic!("{}", error.emit_to_string(TRIANGLE_SHADER_SOURCE,),))
    }

    #[test]
    fn triangle_shader_is_valid_wgsl() {
        let module = parse_triangle_shader();

        let mut validator = Validator::new(ValidationFlags::all(), Capabilities::default());

        validator
            .validate(&module)
            .expect("Triangle shader validation failed");
    }

    #[test]
    fn triangle_shader_has_vertex_entry_point() {
        let module = parse_triangle_shader();

        assert!(
            module
                .entry_points
                .iter()
                .any(|entry| { entry.name == "vs_main" && entry.stage == ShaderStage::Vertex }),
        );
    }

    #[test]
    fn triangle_shader_has_fragment_entry_point() {
        let module = parse_triangle_shader();

        assert!(
            module
                .entry_points
                .iter()
                .any(|entry| { entry.name == "fs_main" && entry.stage == ShaderStage::Fragment }),
        );
    }

    #[test]
    fn vertex_shader_outputs_a_position() {
        let module = parse_triangle_shader();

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
        let module = parse_triangle_shader();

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
    fn fragment_shader_uses_color_interface() {
        let module = parse_triangle_shader();

        let entry = module
            .entry_points
            .iter()
            .find(|entry| entry.name == "fs_main" && entry.stage == ShaderStage::Fragment)
            .expect("Missing fragment shader");

        let arguments = &entry.function.arguments;

        assert_eq!(arguments.len(), 1, "Expected one fragment shader input",);

        let input = &arguments[0];

        assert!(
            matches!(
                input.binding.as_ref(),
                Some(naga::Binding::Location { location: 0, .. })
            ),
            "Fragment color must use location 0",
        );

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
    fn vertex_shader_has_position_and_color_inputs() {
        let module = parse_triangle_shader();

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

        let expected_attributes = [("position", 0), ("color", 1)];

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
        let module = parse_triangle_shader();

        let uniform = module
            .global_variables
            .iter()
            .find_map(|(_, variable)| {
                if variable.name.as_deref() == Some("uniforms") {
                    Some(variable)
                } else {
                    None
                }
            })
            .expect("Missing transform uniform");

        assert_eq!(uniform.space, naga::AddressSpace::Uniform,);

        let binding = uniform.binding.as_ref().expect("Missing uniform binding");

        assert_eq!(binding.group, 0);
        assert_eq!(binding.binding, 0);

        let naga::TypeInner::Struct { span, .. } = &module.types[uniform.ty].inner else {
            panic!("Expected a uniform structure");
        };

        assert_eq!(*span, 64);
    }
}
