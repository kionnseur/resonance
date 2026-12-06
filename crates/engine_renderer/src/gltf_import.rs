use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::Arc,
};

use crate::model::{Model, ModelNode, ModelPrimitive};
use glam::Mat4;

use crate::{
    error::RendererError,
    geometry::Vertex,
    lod::LodChain,
    material::{Material, MaterialBinding},
    mesh_data::MeshData,
    resource_cache::ResourceCache,
    sampler::SamplerConfig,
};
use gltf::texture::{MagFilter, MinFilter, WrappingMode};
use wgpu::{AddressMode, FilterMode, MipmapFilterMode};

type ImportedPrimitive = (Arc<LodChain>, Arc<MaterialBinding>);

fn invalid(message: impl std::fmt::Display) -> RendererError {
    RendererError::ModelImport(message.to_string())
}

fn address(mode: WrappingMode) -> AddressMode {
    match mode {
        WrappingMode::ClampToEdge => AddressMode::ClampToEdge,
        WrappingMode::MirroredRepeat => AddressMode::MirrorRepeat,
        WrappingMode::Repeat => AddressMode::Repeat,
    }
}

fn sampler_config(sampler: gltf::texture::Sampler<'_>) -> SamplerConfig {
    let mag_filter = match sampler.mag_filter().unwrap_or(MagFilter::Linear) {
        MagFilter::Nearest => FilterMode::Nearest,
        MagFilter::Linear => FilterMode::Linear,
    };
    let (min_filter, mipmap_filter, lod_max_clamp) = match sampler
        .min_filter()
        .unwrap_or(MinFilter::LinearMipmapLinear)
    {
        MinFilter::Nearest => (FilterMode::Nearest, MipmapFilterMode::Nearest, 0),
        MinFilter::Linear => (FilterMode::Linear, MipmapFilterMode::Nearest, 0),
        MinFilter::NearestMipmapNearest => (FilterMode::Nearest, MipmapFilterMode::Nearest, 32),
        MinFilter::LinearMipmapNearest => (FilterMode::Linear, MipmapFilterMode::Nearest, 32),
        MinFilter::NearestMipmapLinear => (FilterMode::Nearest, MipmapFilterMode::Linear, 32),
        MinFilter::LinearMipmapLinear => (FilterMode::Linear, MipmapFilterMode::Linear, 32),
    };
    SamplerConfig {
        address_mode_u: address(sampler.wrap_s()),
        address_mode_v: address(sampler.wrap_t()),
        mag_filter,
        min_filter,
        mipmap_filter,
        lod_max_clamp,
    }
}

fn rgba(data: &gltf::image::Data) -> Result<image::RgbaImage, RendererError> {
    use gltf::image::Format;
    let w = data.width;
    let h = data.height;
    // Convert supported decoded image layouts to the renderer's RGBA8 format.
    let result = match data.format {
        Format::R8 => image::GrayImage::from_raw(w, h, data.pixels.clone())
            .map(|i| image::DynamicImage::ImageLuma8(i).to_rgba8()),
        Format::R8G8 => image::GrayAlphaImage::from_raw(w, h, data.pixels.clone())
            .map(|i| image::DynamicImage::ImageLumaA8(i).to_rgba8()),
        Format::R8G8B8 => image::RgbImage::from_raw(w, h, data.pixels.clone())
            .map(|i| image::DynamicImage::ImageRgb8(i).to_rgba8()),
        Format::R8G8B8A8 => image::RgbaImage::from_raw(w, h, data.pixels.clone()),
        _ => {
            return Err(invalid(
                "Unsupported decoded image format (expected 8-bit channels)",
            ));
        }
    };
    result.ok_or_else(|| invalid("Invalid decoded image length"))
}

fn geometry(
    primitive: &gltf::Primitive<'_>,
    buffers: &[gltf::buffer::Data],
) -> Result<MeshData, RendererError> {
    if primitive.mode() != gltf::mesh::Mode::Triangles {
        return Err(invalid("Only triangle lists are supported"));
    }
    let reader =
        primitive.reader(|buffer| buffers.get(buffer.index()).map(|data| data.0.as_slice()));
    let positions: Vec<_> = reader
        .read_positions()
        .ok_or_else(|| invalid("Missing POSITION"))?
        .collect();
    let count = positions.len();
    let count_u32 = u32::try_from(count).map_err(invalid)?;
    let indices: Vec<u32> = reader
        .read_indices()
        .map_or_else(|| (0..count_u32).collect(), |i| i.into_u32().collect());
    let normals: Option<Vec<_>> = reader.read_normals().map(Iterator::collect);
    if primitive.indices().is_some() && reader.read_indices().is_none() {
        return Err(invalid("Unable to read declared indices"));
    }
    if primitive.get(&gltf::Semantic::Normals).is_some() && normals.is_none() {
        return Err(invalid("Unable to read declared normals"));
    }
    let colors: Option<Vec<_>> = reader.read_colors(0).map(|c| c.into_rgb_f32().collect());
    let uvs: Option<Vec<_>> = reader.read_tex_coords(0).map(|u| u.into_f32().collect());
    if (primitive.get(&gltf::Semantic::Colors(0)).is_some() && colors.is_none())
        || (primitive.get(&gltf::Semantic::TexCoords(0)).is_some() && uvs.is_none())
    {
        return Err(invalid("Unable to read declared vertex attributes"));
    }
    if normals.as_ref().is_some_and(|v| v.len() != count)
        || colors.as_ref().is_some_and(|v| v.len() != count)
        || uvs.as_ref().is_some_and(|v| v.len() != count)
    {
        return Err(invalid("Attribute counts differ from POSITION"));
    }
    if indices.iter().any(|&i| i as usize >= count) || !indices.len().is_multiple_of(3) {
        return Err(invalid("Invalid triangle indices"));
    }
    let vertices: Vec<_> = positions
        .into_iter()
        .enumerate()
        .map(|(i, position)| Vertex {
            position,
            color: colors.as_ref().map_or([1.0; 3], |v| v[i]),
            normal: normals.as_ref().map_or([0.0; 3], |v| v[i]),
            uv: uvs.as_ref().map_or([0.0; 2], |v| v[i]),
        })
        .collect();
    // Validate source attributes even if flat shading discards unused vertices.
    if vertices.iter().any(|vertex| {
        !vertex
            .position
            .iter()
            .chain(&vertex.color)
            .chain(&vertex.normal)
            .chain(&vertex.uv)
            .all(|value| value.is_finite())
    }) {
        return Err(invalid("Non-finite source vertex attribute"));
    }
    if normals.is_some() {
        return MeshData::new(vertices, indices).map_err(invalid);
    }
    // Missing normals require flat shading: split shared vertices per triangle.
    let mut flat = Vec::with_capacity(indices.len());
    for &[a, b, c] in indices.as_chunks::<3>().0 {
        let mut triangle = [
            vertices[a as usize],
            vertices[b as usize],
            vertices[c as usize],
        ];
        let [p, q, r] = triangle.map(|v| v.position.map(f64::from));
        let u: [f64; 3] = std::array::from_fn(|i| q[i] - p[i]);
        let v: [f64; 3] = std::array::from_fn(|i| r[i] - p[i]);
        let cross = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let length = cross.iter().map(|x| x * x).sum::<f64>().sqrt();
        if !length.is_finite() || length == 0.0 {
            return Err(invalid("Cannot generate normal for degenerate triangle"));
        }
        for vertex in &mut triangle {
            vertex.normal = cross.map(|x| (x / length) as f32);
        }
        flat.extend(triangle);
    }
    let count = u32::try_from(flat.len()).map_err(invalid)?;
    MeshData::new(flat, (0..count).collect()).map_err(invalid)
}

pub(crate) fn load(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    cache: &mut ResourceCache,
    path: &Path,
) -> Result<Model, RendererError> {
    let path = path.canonicalize().map_err(invalid)?;
    let (document, buffers, images) = gltf::import(&path).map_err(invalid)?;
    if document.extensions_required().next().is_some() {
        return Err(invalid("Required glTF extensions are not supported"));
    }
    let scene = document
        .default_scene()
        .or_else(|| document.scenes().next())
        .ok_or_else(|| invalid("Model has no scene"))?;
    let mut stack: Vec<_> = scene
        .nodes()
        .map(|node| (node, None, Mat4::IDENTITY))
        .collect();
    stack.reverse();
    let mut visited = HashSet::new();
    let mut mesh_resources: HashMap<usize, Vec<ImportedPrimitive>> = HashMap::new();
    let mut result = Vec::new();
    let mut nodes = Vec::new();
    while let Some((node, parent_index, parent)) = stack.pop() {
        if !visited.insert(node.index()) {
            return Err(invalid("Repeated or cyclic scene node"));
        }
        if node.skin().is_some() {
            return Err(invalid("Skinned nodes are not supported"));
        }
        let local = Mat4::from_cols_array_2d(&node.transform().matrix());
        let world = parent * local;
        crate::model::checked_normal_matrix(local)?;
        crate::model::checked_normal_matrix(world)?;
        let node_index = nodes.len();
        nodes.push(ModelNode {
            source_index: node.index(),
            parent: parent_index,
            local,
        });
        let children: Vec<_> = node.children().collect();
        stack.extend(
            children
                .into_iter()
                .rev()
                .map(|child| (child, Some(node_index), world)),
        );
        let Some(mesh) = node.mesh() else { continue };
        let mesh_index = mesh.index();
        let resources = match mesh_resources.entry(mesh_index) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let mut resources = Vec::new();
                for primitive in mesh.primitives() {
                    if primitive.morph_targets().next().is_some() {
                        return Err(invalid("Morph targets are not supported"));
                    }
                    let data = geometry(&primitive, &buffers)?;
                    let source = primitive.material();
                    if source.alpha_mode() != gltf::material::AlphaMode::Opaque
                        || source.double_sided()
                    {
                        return Err(invalid("Only opaque, single-sided materials are supported"));
                    }
                    let pbr = source.pbr_metallic_roughness();
                    let [r, g, b, _] = pbr.base_color_factor();
                    let roughness = pbr.roughness_factor();
                    if ![r, g, b, roughness].iter().all(|v| (0.0..=1.0).contains(v)) {
                        return Err(invalid("Invalid material factors"));
                    }
                    let material = Material {
                        base_color: [r, g, b],
                        shininess: ((1.0 - roughness).powi(2) * 128.0).max(1.0),
                        ..Material::PLASTIC
                    };
                    let (texture, config) = if let Some(info) = pbr.base_color_texture() {
                        if info.tex_coord() != 0 {
                            return Err(invalid("Only TEXCOORD_0 is supported"));
                        }
                        if primitive.get(&gltf::Semantic::TexCoords(0)).is_none() {
                            return Err(invalid("Textured primitive is missing TEXCOORD_0"));
                        }
                        let texture = info.texture();
                        let index = texture.source().index();
                        let image =
                            rgba(images.get(index).ok_or_else(|| invalid("Missing image"))?)?;
                        (
                            cache.imported_texture(device, queue, &path, index, &image)?,
                            sampler_config(texture.sampler()),
                        )
                    } else {
                        (cache.white_texture(device, queue), SamplerConfig::default())
                    };
                    let sampler = cache.get_sampler(device, config);
                    let binding = Arc::new(MaterialBinding::new(
                        device, layout, material, &texture, &sampler,
                    ));
                    let gpu = cache
                        .imported_mesh(device, &path, mesh.index(), primitive.index(), &data)
                        .map_err(invalid)?;
                    resources.push((Arc::new(LodChain::single(gpu)), binding));
                }
                entry.insert(resources)
            }
        };
        for (lod, material) in resources.iter() {
            result.push(ModelPrimitive {
                lod: Arc::clone(lod),
                material: Arc::clone(material),
                node: node_index,
            });
        }
    }
    if result.is_empty() {
        return Err(invalid("Model contains no primitives"));
    }
    Ok(Model::new(nodes, result))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pyramid_decodes_without_gpu() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/models/demo_pyramid.glb");
        let (document, buffers, images) = gltf::import(path).unwrap();
        let primitive = document
            .meshes()
            .next()
            .unwrap()
            .primitives()
            .next()
            .unwrap();
        assert!(primitive.indices().is_none());
        assert!(primitive.get(&gltf::Semantic::Normals).is_none());
        let data = geometry(&primitive, &buffers).unwrap();
        assert_eq!(data.vertices().len(), 18);
        assert!(
            matches!(data.indices(), crate::mesh_data::MeshIndices::U16(indices) if indices.len() == 18)
        );
        for vertex in data.vertices() {
            assert!((glam::Vec3::from_array(vertex.normal).length() - 1.0).abs() < 1e-5);
            assert_eq!(vertex.color, [1.0; 3]);
        }
        let image = rgba(&images[0]).unwrap();
        assert_eq!(image.dimensions(), (16, 16));
    }

    #[test]
    fn grayscale_alpha_conversion() {
        let source = gltf::image::Data {
            pixels: vec![42, 128],
            width: 1,
            height: 1,
            format: gltf::image::Format::R8G8,
        };
        assert_eq!(rgba(&source).unwrap().as_raw(), &[42, 42, 42, 128]);
    }

    #[test]
    fn malformed_triangle_mode_is_rejected() {
        let source = br#"{"asset":{"version":"2.0"},"meshes":[{"primitives":[{"attributes":{"POSITION":0},"mode":0}]}],"buffers":[{"byteLength":12,"uri":"points.bin"}],"bufferViews":[{"buffer":0,"byteLength":12}],"accessors":[{"bufferView":0,"componentType":5126,"count":1,"type":"VEC3","min":[0,0,0],"max":[0,0,0]}]}"#;
        let document = gltf::Gltf::from_slice(source).unwrap();
        let primitive = document
            .meshes()
            .next()
            .unwrap()
            .primitives()
            .next()
            .unwrap();
        assert!(geometry(&primitive, &[]).is_err());
    }
}
