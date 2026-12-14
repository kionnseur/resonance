use std::{collections::HashMap, fs::File, io::Read, path::Path, sync::Arc};

use crate::model::{Model, ModelPrimitive};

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
type ImportedDocument = (
    gltf::Document,
    Vec<gltf::buffer::Data>,
    Vec<gltf::image::Data>,
);

pub(crate) fn invalid(message: impl std::fmt::Display) -> RendererError {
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

pub(crate) fn geometry(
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
    build_model(
        device,
        queue,
        layout,
        cache,
        &path,
        (document, buffers, images),
    )
}

// Document assets are local, self-contained GLBs. Read and validate a single
// byte snapshot before decoding; no URI can trigger filesystem access.
pub const MAX_DOCUMENT_GLB_BYTES: u64 = 64 * 1024 * 1024;

fn document_glb(bytes: &[u8]) -> Result<gltf::Gltf, RendererError> {
    if bytes.len() as u64 > MAX_DOCUMENT_GLB_BYTES {
        return Err(invalid("Document GLB exceeds 64 MiB"));
    }
    if bytes.len() < 12 || !bytes.starts_with(b"glTF") {
        return Err(invalid("Expected a binary GLB document asset"));
    }
    let version = u32::from_le_bytes(bytes[4..8].try_into().expect("checked header length"));
    let length = u32::from_le_bytes(bytes[8..12].try_into().expect("checked header length"));
    if version != 2 || length as usize != bytes.len() {
        return Err(invalid("Invalid GLB version or declared length"));
    }
    let mut remaining = &bytes[12..];
    while !remaining.is_empty() {
        if remaining.len() < 8 {
            return Err(invalid("Truncated GLB chunk header"));
        }
        let size =
            u32::from_le_bytes(remaining[..4].try_into().expect("checked chunk header")) as usize;
        if !size.is_multiple_of(4) || size > remaining.len() - 8 {
            return Err(invalid("Invalid GLB chunk length"));
        }
        remaining = &remaining[8 + size..];
    }
    let gltf = gltf::Gltf::from_slice(bytes).map_err(invalid)?;
    if gltf
        .document
        .buffers()
        .any(|buffer| matches!(buffer.source(), gltf::buffer::Source::Uri(_)))
        || gltf
            .document
            .images()
            .any(|image| matches!(image.source(), gltf::image::Source::Uri { .. }))
    {
        return Err(invalid(
            "Document GLB must not contain buffer or image URIs",
        ));
    }
    let blob = gltf
        .blob
        .as_ref()
        .ok_or_else(|| invalid("Missing GLB binary chunk"))?;
    // gltf's image importer slices buffer views directly. Check their ranges
    // against the declared buffer and actual binary payload before decoding.
    let mut buffers = gltf.document.buffers();
    let buffer = buffers
        .next()
        .ok_or_else(|| invalid("Missing GLB buffer"))?;
    if buffers.next().is_some() || buffer.length() > blob.len() {
        return Err(invalid("Invalid GLB buffer length or count"));
    }
    for view in gltf.document.views() {
        if view
            .offset()
            .checked_add(view.length())
            .is_none_or(|end| end > buffer.length())
        {
            return Err(invalid("GLB buffer view outside declared buffer"));
        }
    }
    Ok(gltf)
}

pub(crate) fn load_document(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    path: &Path,
) -> Result<Model, RendererError> {
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(invalid)?
        .take(MAX_DOCUMENT_GLB_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(invalid)?;
    if bytes.len() as u64 > MAX_DOCUMENT_GLB_BYTES {
        return Err(invalid("Document GLB exceeds 64 MiB"));
    }
    let imported = import_document_bytes(&bytes)?;
    // Do not reuse path-keyed resources from a previous file revision. The
    // model/material Arcs keep this transaction's GPU resources alive.
    let mut cache = ResourceCache::new();
    build_model(device, queue, layout, &mut cache, path, imported)
}

fn import_document_bytes(bytes: &[u8]) -> Result<ImportedDocument, RendererError> {
    let gltf::Gltf { document, blob } = document_glb(bytes)?;
    let buffers = gltf::import_buffers(&document, None, blob).map_err(invalid)?;
    let images = gltf::import_images(&document, None, &buffers).map_err(invalid)?;
    Ok((document, buffers, images))
}

fn build_model(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    cache: &mut ResourceCache,
    path: &Path,
    imported: ImportedDocument,
) -> Result<Model, RendererError> {
    let (document, buffers, images) = imported;
    let decoded = crate::gltf_animation::decode_scene(&document, &buffers)?;
    let meshes: Vec<_> = document.meshes().collect();
    let mut mesh_resources: HashMap<usize, Vec<ImportedPrimitive>> = HashMap::new();
    let mut result = Vec::new();
    for imported in decoded.animation.primitives() {
        let mesh_index = imported.source_mesh;
        let mesh = &meshes[mesh_index];
        let resources = match mesh_resources.entry(mesh_index) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let mut resources = Vec::new();
                for primitive in mesh.primitives() {
                    let data = decoded
                        .meshes
                        .get(&(mesh_index, primitive.index()))
                        .ok_or_else(|| invalid("Missing decoded geometry"))?;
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
                            cache.imported_texture(device, queue, path, index, &image)?,
                            sampler_config(texture.sampler()),
                        )
                    } else {
                        (cache.white_texture(device, queue), SamplerConfig::default())
                    };
                    let sampler = cache.get_sampler(device, config);
                    let binding = Arc::new(MaterialBinding::new(
                        device, layout, material, &texture, &sampler,
                    ));
                    let gpu = if decoded.animation.has_skinning() {
                        // A freshly decoded influence stream must match the exact mesh revision.
                        Arc::new(crate::mesh::Mesh::from_data(device, data).map_err(invalid)?)
                    } else {
                        cache
                            .imported_mesh(device, path, mesh.index(), primitive.index(), data)
                            .map_err(invalid)?
                    };
                    resources.push((Arc::new(LodChain::single(gpu)), binding));
                }
                entry.insert(resources)
            }
        };
        let (lod, material) = resources
            .get(imported.source_primitive)
            .ok_or_else(|| invalid("Missing imported primitive resource"))?;
        result.push(ModelPrimitive {
            lod: Arc::clone(lod),
            material: Arc::clone(material),
            node: imported.node,
        });
    }
    Model::with_imported_animation(device, decoded.animation, result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_glb(json: &[u8], payload: &[u8]) -> Vec<u8> {
        let mut json = json.to_vec();
        json.resize(json.len().next_multiple_of(4), b' ');
        let mut bin = payload.to_vec();
        bin.resize(bin.len().next_multiple_of(4), 0);
        let length = 28 + json.len() + bin.len();
        let mut bytes = b"glTF".to_vec();
        bytes.extend(2_u32.to_le_bytes());
        bytes.extend(u32::try_from(length).unwrap().to_le_bytes());
        bytes.extend(u32::try_from(json.len()).unwrap().to_le_bytes());
        bytes.extend(b"JSON");
        bytes.extend(json);
        bytes.extend(u32::try_from(bin.len()).unwrap().to_le_bytes());
        bytes.extend(b"BIN\0");
        bytes.extend(bin);
        bytes
    }

    #[test]
    fn document_glb_rejects_all_uri_sources() {
        for json in [
            br#"{"asset":{"version":"2.0"},"buffers":[{"byteLength":4,"uri":"../outside.bin"}]}"#.as_slice(),
            br#"{"asset":{"version":"2.0"},"buffers":[{"byteLength":4}],"images":[{"uri":"../outside.png"}]}"#.as_slice(),
            br#"{"asset":{"version":"2.0"},"buffers":[{"byteLength":4,"uri":"data:application/octet-stream;base64,AAAAAA=="}]}"#.as_slice(),
        ] {
            let result = document_glb(&make_glb(json, &[0; 4]));
            assert!(matches!(result, Err(RendererError::ModelImport(message)) if message.contains("URIs")));
        }
        assert!(document_glb(br#"{"asset":{"version":"2.0"}}"#).is_err());
    }

    #[test]
    fn document_glb_rejects_out_of_range_buffer_view() {
        let mut malformed = b"glTF".to_vec();
        malformed.extend(2_u32.to_le_bytes());
        malformed.extend(0_u32.to_le_bytes());
        assert!(document_glb(&malformed).is_err());
        let json = br#"{"asset":{"version":"2.0"},"buffers":[{"byteLength":4}],"bufferViews":[{"buffer":0,"byteOffset":0,"byteLength":8}]}"#;
        assert!(document_glb(&make_glb(json, &[0; 4])).is_err());
    }

    #[test]
    fn every_truncated_room_glb_is_rejected() {
        let bytes = include_bytes!("../../../assets/models/ch16_room_block.glb");
        for end in 0..bytes.len() {
            assert!(document_glb(&bytes[..end]).is_err(), "prefix length {end}");
        }
        assert!(document_glb(bytes).is_ok());
    }

    #[test]
    fn real_room_assets_decode_without_gpu() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/models");
        for (name, primitive_count) in [("ch16_room_block.glb", 1), ("demo_composite.glb", 3)] {
            let bytes = std::fs::read(root.join(name)).unwrap();
            let (document, buffers, _) = import_document_bytes(&bytes).unwrap();
            let decoded = crate::gltf_animation::decode_scene(&document, &buffers).unwrap();
            assert_eq!(decoded.animation.primitives().len(), primitive_count);
            assert!(!decoded.animation.has_skinning());
            if name == "ch16_room_block.glb" {
                let mesh = &decoded.meshes[&(0, 0)];
                assert_eq!(mesh.vertices().len(), 24);
                assert!(
                    matches!(mesh.indices(), crate::mesh_data::MeshIndices::U16(indices) if indices.len() == 36)
                );
            }
        }
    }

    #[test]
    #[ignore = "Requires a compatible GPU adapter"]
    fn document_glb_upload_and_room_floor_instance() {
        use crate::{material::MaterialBinding, model::ModelInstance, uniform::TransformBinding};
        use glam::{Mat4, Quat, Vec3};
        pollster::block_on(async {
            let (device, queue) = crate::gpu_resource_tests::create_test_device().await;
            let material = MaterialBinding::create_layout(&device);
            let transform = TransformBinding::create_layout(&device);
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/models");
            for _ in 0..8 {
                let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
                let block = Arc::new(
                    load_document(
                        &device,
                        &queue,
                        &material,
                        &root.join("ch16_room_block.glb"),
                    )
                    .unwrap(),
                );
                let composite = Arc::new(
                    load_document(&device, &queue, &material, &root.join("demo_composite.glb"))
                        .unwrap(),
                );
                let floor = ModelInstance::new(
                    &device,
                    &transform,
                    block,
                    Mat4::from_scale_rotation_translation(
                        Vec3::new(8.0, 0.2, 8.0),
                        Quat::IDENTITY,
                        Vec3::new(0.0, -0.1, -7.0),
                    ),
                )
                .unwrap();
                let ornament =
                    ModelInstance::new(&device, &transform, composite, Mat4::IDENTITY).unwrap();
                let bounds = floor.world_aabb().unwrap();
                for (actual, expected) in bounds.min.into_iter().zip([-4.0, -0.2, -11.0]) {
                    assert!((actual - expected).abs() < 1e-5);
                }
                for (actual, expected) in bounds.max.into_iter().zip([4.0, 0.0, -3.0]) {
                    assert!((actual - expected).abs() < 1e-5);
                }
                for object in floor.objects().iter().chain(ornament.objects()) {
                    object.update_uniform(&queue, Mat4::IDENTITY);
                }
                queue.submit([]);
                device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                assert!(scope.pop().await.is_none());
            }
        });
    }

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
