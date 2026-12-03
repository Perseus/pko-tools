use core::f32;
use std::{
    collections::{BTreeMap, HashMap},
    io::{Cursor, Seek},
    path::Path,
};

use crate::{
    client_paths,
    d3d::{D3DPrimitiveType, D3DVertexElement9},
    item::model::decode_pko_texture,
    map::scene_model::decode_dds_with_alpha,
    math::{coord_transform::CoordTransform, LwVector2, LwVector3},
    text_encoding::decode_gbk_text,
};
use ::gltf::{
    json::{
        accessor::{ComponentType, GenericComponentType},
        image::MimeType,
        material::{EmissiveFactor, PbrBaseColorFactor, PbrMetallicRoughness, StrengthFactor},
        texture,
        validation::{Checked, USize64},
        Accessor, Index,
    },
    material::AlphaMode,
    texture::MagFilter,
    Semantic,
};
use base64::{prelude::BASE64_STANDARD, Engine};
use binrw::BinWrite;
use cgmath::{Vector2, Vector3};
use serde::{Deserialize, Serialize};
use serde_json::{json, value::RawValue};

fn read_u16_le(r: &mut impl std::io::Read) -> std::io::Result<u16> {
    let mut buf = [0u8; 2];
    r.read_exact(&mut buf)?;
    Ok(u16::from_le_bytes(buf))
}

fn read_u8_le(r: &mut impl std::io::Read) -> std::io::Result<u8> {
    let mut buf = [0u8; 1];
    r.read_exact(&mut buf)?;
    Ok(buf[0])
}

fn read_u32_le(r: &mut impl std::io::Read) -> std::io::Result<u32> {
    let mut buf = [0u8; 4];
    r.read_exact(&mut buf)?;
    Ok(u32::from_le_bytes(buf))
}

fn read_primitive_indices(
    primitive: &::gltf::Primitive<'_>,
    buffers: &[::gltf::buffer::Data],
    vertex_count: usize,
    coordinate_restore: Option<&CoordTransform>,
) -> anyhow::Result<Vec<u32>> {
    let mut index_seq = if let Some(gltf_vi_accessor) = primitive.indices() {
        let gltf_vi_view = gltf_vi_accessor
            .view()
            .ok_or_else(|| anyhow::anyhow!("glTF index accessor has no buffer view"))?;
        let gltf_vi_buffer = gltf_vi_view.buffer();
        let gltf_vi_data_idx = gltf_vi_accessor.offset() + gltf_vi_view.offset();
        let gltf_vi_data = buffers
            .get(gltf_vi_buffer.index())
            .ok_or_else(|| anyhow::anyhow!("glTF index buffer {} missing", gltf_vi_buffer.index()))?
            .0
            .as_slice();
        let gltf_vi_data_as_slice = gltf_vi_data.get(gltf_vi_data_idx..).ok_or_else(|| {
            anyhow::anyhow!(
                "glTF index accessor starts at byte {}, past buffer length {}",
                gltf_vi_data_idx,
                gltf_vi_data.len()
            )
        })?;
        let mut vi_reader = std::io::Cursor::new(gltf_vi_data_as_slice);
        let mut indices = Vec::with_capacity(gltf_vi_accessor.count());

        match gltf_vi_accessor.data_type() {
            gltf::accessor::DataType::U8 => {
                for _ in 0..gltf_vi_accessor.count() {
                    indices.push(read_u8_le(&mut vi_reader)? as u32);
                }
            }
            gltf::accessor::DataType::U16 => {
                for _ in 0..gltf_vi_accessor.count() {
                    indices.push(read_u16_le(&mut vi_reader)? as u32);
                }
            }
            gltf::accessor::DataType::U32 => {
                for _ in 0..gltf_vi_accessor.count() {
                    indices.push(read_u32_le(&mut vi_reader)?);
                }
            }
            _ => {
                return Err(anyhow::anyhow!(
                    "Unsupported index data type: {:?}",
                    gltf_vi_accessor.data_type()
                ));
            }
        }

        indices
    } else {
        if primitive.mode() != ::gltf::mesh::Mode::Triangles {
            anyhow::bail!(
                "Non-indexed glTF primitive mode {:?} is not supported for character import",
                primitive.mode()
            );
        }
        if vertex_count % 3 != 0 {
            anyhow::bail!(
                "Non-indexed glTF triangle primitive has {} vertices, which is not divisible by 3",
                vertex_count
            );
        }
        (0..vertex_count as u32).collect()
    };

    if let Some(ct) = coordinate_restore {
        ct.reverse_indices(&mut index_seq);
    }

    Ok(index_seq)
}

fn decode_texture_stem(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .position(|&byte| byte == b'\0' || byte == b'.')
        .unwrap_or(bytes.len());
    decode_gbk_text(&bytes[..end]).trim().to_string()
}

fn decode_texture_file_name(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .position(|&byte| byte == b'\0')
        .unwrap_or(bytes.len());
    decode_gbk_text(&bytes[..end]).trim().to_string()
}

use super::{
    model::LW_MAX_TEXTURESTAGE_NUM,
    texture::{CharMaterialTextureInfo, MaterialTextureInfoTransparencyType, RenderStateAtom},
    GLTFFieldsToAggregate,
};

pub const LW_MESH_RS_NUM: usize = 8;

pub const D3DFVF_RESERVED0: u32 = 0x001;
pub const D3DFVF_POSITION_MASK: u32 = 0x00E;
pub const D3DFVF_XYZ: u32 = 0x002;
pub const D3DFVF_XYZRHW: u32 = 0x004;
pub const D3DFVF_XYZB1: u32 = 0x006;
pub const D3DFVF_XYZB2: u32 = 0x008;
pub const D3DFVF_XYZB3: u32 = 0x00a;
pub const D3DFVF_XYZB4: u32 = 0x00c;
pub const D3DFVF_XYZB5: u32 = 0x00e;

pub const D3DFVF_NORMAL: u32 = 0x010;
pub const D3DFVF_PSIZE: u32 = 0x020;
pub const D3DFVF_DIFFUSE: u32 = 0x040;
pub const D3DFVF_SPECULAR: u32 = 0x080;

pub const D3DFVF_TEXCOUNT_MASK: u32 = 0xf00;
pub const D3DFVF_TEXCOUNT_SHIFT: u32 = 8;
pub const D3DFVF_TEX0: u32 = 0x000;
pub const D3DFVF_TEX1: u32 = 0x100;
pub const D3DFVF_TEX2: u32 = 0x200;
pub const D3DFVF_TEX3: u32 = 0x300;
pub const D3DFVF_TEX4: u32 = 0x400;
pub const D3DFVF_TEX5: u32 = 0x500;
pub const D3DFVF_TEX6: u32 = 0x600;
pub const D3DFVF_TEX7: u32 = 0x700;
pub const D3DFVF_TEX8: u32 = 0x800;

pub const D3DFVF_LASTBETA_UBYTE4: u32 = 0x1000;

pub const D3DFVF_RESERVED2: u32 = 0xE000;

#[derive(Debug, Clone, Default, Serialize, BinWrite)]
pub struct CharacterMeshBlendInfo {
    pub indexd: u32,
    pub weight: [f32; 4],
}

#[derive(Debug, Clone, Serialize, BinWrite)]
pub struct CharacterMeshSubsetInfo {
    pub primitive_num: u32,
    pub start_index: u32,
    pub vertex_num: u32,
    pub min_index: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PkoMeshPrimitiveExtras {
    pko_mesh: PkoMeshMetadata,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pko_coordinate_space: Option<String>,
}

const PKO_COORDINATE_SPACE_GLTF_Y_UP: &str = "gltf_y_up_from_pko_lh_z_up";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PkoMeshMetadata {
    header: PkoMeshHeaderMetadata,
    bone_index_seq: Vec<u32>,
    blend_indexd_seq: Vec<u32>,
    subset_seq: Vec<PkoMeshSubsetMetadata>,
    vertex_element_seq: Vec<PkoVertexElementMetadata>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PkoMeshHeaderMetadata {
    fvf: u32,
    pt_type: u32,
    bone_infl_factor: u32,
    rs_set: [RenderStateAtom; LW_MESH_RS_NUM],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PkoMeshSubsetMetadata {
    primitive_num: u32,
    start_index: u32,
    vertex_num: u32,
    min_index: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PkoVertexElementMetadata {
    stream: u16,
    offset: u16,
    #[serde(rename = "type")]
    element_type: u8,
    method: u8,
    usage: u8,
    usage_index: u8,
}

impl From<&CharacterMeshInfo> for PkoMeshMetadata {
    fn from(mesh: &CharacterMeshInfo) -> Self {
        Self {
            header: PkoMeshHeaderMetadata {
                fvf: mesh.header.fvf,
                pt_type: mesh.header.pt_type as u32,
                bone_infl_factor: mesh.header.bone_infl_factor,
                rs_set: mesh.header.rs_set,
            },
            bone_index_seq: mesh.bone_index_seq.clone(),
            blend_indexd_seq: mesh.blend_seq.iter().map(|blend| blend.indexd).collect(),
            subset_seq: mesh
                .subset_seq
                .iter()
                .map(|subset| PkoMeshSubsetMetadata {
                    primitive_num: subset.primitive_num,
                    start_index: subset.start_index,
                    vertex_num: subset.vertex_num,
                    min_index: subset.min_index,
                })
                .collect(),
            vertex_element_seq: mesh
                .vertex_element_seq
                .iter()
                .map(|element| PkoVertexElementMetadata {
                    stream: element.stream,
                    offset: element.offset,
                    element_type: element._type,
                    method: element.method,
                    usage: element.usage,
                    usage_index: element.usage_index,
                })
                .collect(),
        }
    }
}

impl From<&PkoMeshSubsetMetadata> for CharacterMeshSubsetInfo {
    fn from(subset: &PkoMeshSubsetMetadata) -> Self {
        Self {
            primitive_num: subset.primitive_num,
            start_index: subset.start_index,
            vertex_num: subset.vertex_num,
            min_index: subset.min_index,
        }
    }
}

impl From<&PkoVertexElementMetadata> for D3DVertexElement9 {
    fn from(element: &PkoVertexElementMetadata) -> Self {
        Self {
            stream: element.stream,
            offset: element.offset,
            _type: element.element_type,
            method: element.method,
            usage: element.usage,
            usage_index: element.usage_index,
        }
    }
}

#[derive(Debug, Clone, Serialize, BinWrite)]
pub struct CharacterInfoMeshHeader {
    // the type of vertex data available (positions, normals, texture coordinates etc.)
    // looks like its stored as kind of a bitmask
    // so that you can AND it with the flags to check if a certain type of data is available
    // GLTF: `extras`
    pub fvf: u32,

    // the type of primitive that the mesh is made up of
    // GLTF: `mode`
    pub pt_type: D3DPrimitiveType,

    // number of vertices in the mesh
    // GLTF: handled when populating POSITION
    pub vertex_num: u32,

    // number of indices defining the mesh topology
    // GLTF: handled when populating indices
    pub index_num: u32,
    pub subset_num: u32,
    pub bone_index_num: u32,
    pub bone_infl_factor: u32,
    pub vertex_element_num: u32,

    // not sure what its used for yet
    // GLTF: extras
    pub rs_set: [RenderStateAtom; LW_MESH_RS_NUM],
}

impl Default for CharacterInfoMeshHeader {
    fn default() -> Self {
        Self {
            fvf: 0,
            pt_type: D3DPrimitiveType::TriangleList,
            vertex_num: 0,
            index_num: 0,
            subset_num: 0,
            bone_index_num: 0,
            bone_infl_factor: 0,
            vertex_element_num: 0,
            // Use RenderStateAtom::new() which sets state to LW_INVALID_INDEX
            // This indicates empty/unused render state slots
            rs_set: [RenderStateAtom::new(); LW_MESH_RS_NUM],
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CharacterMeshInfo {
    pub header: CharacterInfoMeshHeader,

    // 3d positions of the vertices
    // GLTF: attributes.POSITION
    pub vertex_seq: Vec<LwVector3>,

    // normals of the vertices
    // GLTF: attributes.NORMAL
    pub normal_seq: Vec<LwVector3>,

    // texture coordinates of the vertices
    // GLTF: attributes.TEXCOORD_0, attributes.TEXCOORD_1, attributes.TEXCOORD_2, attributes.TEXCOORD_3
    pub texcoord_seq: [Vec<LwVector2>; LW_MAX_TEXTURESTAGE_NUM as usize],

    // vertex colors
    // GLTF: attributes.COLOR_0
    pub vercol_seq: Vec<u32>,

    // indices defining the mesh topology
    // GLTF: indices
    pub index_seq: Vec<u32>,

    // mapping of bone indices to joints
    // GLTF: skins, reference in mesh node
    pub bone_index_seq: Vec<u32>,

    // blend weights and indices for skinning
    // GLTF: attributes.WEIGHTS_0, attributes.JOINTS_0
    pub blend_seq: Vec<CharacterMeshBlendInfo>,

    // subsets define groups of primitives with specific materials
    // each subset corresponds to a glTF primitive
    // GLTF: primitives
    // map start_index and primtiive_num to define the range of indices for each subset
    pub subset_seq: Vec<CharacterMeshSubsetInfo>,

    // not sure what its used for yet
    // GLTF: extras
    pub vertex_element_seq: Vec<D3DVertexElement9>,
}

impl BinWrite for CharacterMeshInfo {
    type Args<'a> = (u32,);

    fn write_options<W: std::io::Write + Seek>(
        &self,
        writer: &mut W,
        endian: binrw::Endian,
        args: Self::Args<'_>,
    ) -> binrw::BinResult<()> {
        CharacterInfoMeshHeader::write_le(&self.header, writer)?;
        for ves in self.vertex_element_seq.iter() {
            D3DVertexElement9::write_le(ves, writer)?;
        }

        for vertex in self.vertex_seq.iter() {
            LwVector3::write_le(vertex, writer)?;
        }

        for normal in self.normal_seq.iter() {
            LwVector3::write_le(normal, writer)?;
        }

        for texcoord_vec in self.texcoord_seq.iter() {
            for texcoord in texcoord_vec.iter() {
                LwVector2::write_le(texcoord, writer)?;
            }
        }

        for vercol in self.vercol_seq.iter() {
            u32::write_le(vercol, writer)?;
        }

        for joint_weight in self.blend_seq.iter() {
            CharacterMeshBlendInfo::write_le(joint_weight, writer)?;
        }

        for bone_index in self.bone_index_seq.iter() {
            u32::write_le(bone_index, writer)?;
        }

        for index in self.index_seq.iter() {
            u32::write_le(index, writer)?;
        }

        for subset in self.subset_seq.iter() {
            CharacterMeshSubsetInfo::write_le(subset, writer)?;
        }

        Ok(())
    }
}

impl CharacterMeshInfo {
    fn read_primitive_vertex_streams(
        &mut self,
        primitive: &gltf::Primitive<'_>,
        buffers: &[gltf::buffer::Data],
        coordinate_restore: Option<&CoordTransform>,
        joint_seq_u16: &mut Vec<[u16; 4]>,
        weight_seq: &mut Vec<[f32; 4]>,
    ) -> anyhow::Result<()> {
        let reader = primitive.reader(|buffer| {
            buffers
                .get(buffer.index())
                .map(|buffer_data| buffer_data.0.as_slice())
        });

        let positions = reader
            .read_positions()
            .ok_or_else(|| anyhow::anyhow!("glTF primitive has no POSITION attribute"))?;
        for position in positions {
            self.vertex_seq.push(Self::restore_position_from_gltf(
                LwVector3(Vector3::new(position[0], position[1], position[2])),
                coordinate_restore,
            ));
        }

        if let Some(normals) = reader.read_normals() {
            for normal in normals {
                self.normal_seq.push(Self::restore_normal_from_gltf(
                    LwVector3(Vector3::new(normal[0], normal[1], normal[2])),
                    coordinate_restore,
                ));
            }
        }

        if let Some(colors) = reader.read_colors(0) {
            for [r, g, b, a] in colors.into_rgba_f32() {
                let packed = ((r * 255.0).round() as u32)
                    | (((g * 255.0).round() as u32) << 8)
                    | (((b * 255.0).round() as u32) << 16)
                    | (((a * 255.0).round() as u32) << 24);
                self.vercol_seq.push(packed);
            }
        }

        if let Some(joints) = reader.read_joints(0) {
            joint_seq_u16.extend(joints.into_u16());
        }

        if let Some(weights) = reader.read_weights(0) {
            weight_seq.extend(weights.into_f32());
        }

        if let Some(texcoords) = reader.read_tex_coords(0) {
            self.texcoord_seq[0] = texcoords
                .into_f32()
                .map(|uv| LwVector2(Vector2::new(uv[0], uv[1])))
                .collect();
        }

        Ok(())
    }

    fn pko_metadata_extras(&self, ct: Option<&CoordTransform>) -> Option<Box<RawValue>> {
        let extras = PkoMeshPrimitiveExtras {
            pko_mesh: PkoMeshMetadata::from(self),
            pko_coordinate_space: ct.map(|_| PKO_COORDINATE_SPACE_GLTF_Y_UP.to_string()),
        };
        serde_json::to_string(&extras)
            .ok()
            .and_then(|json| RawValue::from_string(json).ok())
    }

    fn pko_metadata_from_primitive(primitive: &gltf::Primitive<'_>) -> Option<PkoMeshMetadata> {
        primitive
            .extras()
            .as_ref()
            .and_then(|extras| serde_json::from_str::<PkoMeshPrimitiveExtras>(extras.get()).ok())
            .map(|extras| extras.pko_mesh)
    }

    fn primitive_needs_pko_coordinate_restore(primitive: &gltf::Primitive<'_>) -> bool {
        let parsed = primitive
            .extras()
            .as_ref()
            .and_then(|extras| serde_json::from_str::<PkoMeshPrimitiveExtras>(extras.get()).ok());

        match parsed {
            Some(extras) => {
                extras.pko_coordinate_space.as_deref() == Some(PKO_COORDINATE_SPACE_GLTF_Y_UP)
            }
            None => true,
        }
    }

    fn restore_position_from_gltf(value: LwVector3, ct: Option<&CoordTransform>) -> LwVector3 {
        if let Some(ct) = ct {
            let [x, y, z] = ct.position(value.to_slice());
            LwVector3(Vector3::new(x, y, z))
        } else {
            value
        }
    }

    fn restore_normal_from_gltf(value: LwVector3, ct: Option<&CoordTransform>) -> LwVector3 {
        if let Some(ct) = ct {
            let [x, y, z] = ct.normal(value.to_slice());
            LwVector3(Vector3::new(x, y, z))
        } else {
            value
        }
    }

    fn pko_bone_index_seq(
        referenced_lab_bones: &[u32],
        metadata: Option<&PkoMeshMetadata>,
    ) -> Vec<u32> {
        if let Some(metadata) = metadata {
            if !metadata.bone_index_seq.is_empty() {
                return metadata.bone_index_seq.clone();
            }
        }

        referenced_lab_bones.to_vec()
    }

    fn apply_pko_metadata(&mut self, metadata: Option<&PkoMeshMetadata>) {
        let Some(metadata) = metadata else {
            return;
        };

        self.header.fvf = metadata.header.fvf;
        self.header.pt_type =
            D3DPrimitiveType::try_from(metadata.header.pt_type).unwrap_or(self.header.pt_type);
        self.header.bone_infl_factor = metadata.header.bone_infl_factor;
        self.header.rs_set = metadata.header.rs_set;

        if !metadata.subset_seq.is_empty() {
            self.subset_seq = metadata
                .subset_seq
                .iter()
                .map(CharacterMeshSubsetInfo::from)
                .collect();
            self.header.subset_num = self.subset_seq.len() as u32;
        }

        if !metadata.vertex_element_seq.is_empty() {
            self.vertex_element_seq = metadata
                .vertex_element_seq
                .iter()
                .map(D3DVertexElement9::from)
                .collect();
            self.header.vertex_element_num = self.vertex_element_seq.len() as u32;
        }

        if metadata.blend_indexd_seq.len() == self.blend_seq.len() {
            for (blend, &indexd) in self.blend_seq.iter_mut().zip(&metadata.blend_indexd_seq) {
                blend.indexd = indexd;
            }
        }

        self.header.vertex_num = self.vertex_seq.len() as u32;
        self.header.index_num = self.index_seq.len() as u32;
        self.header.bone_index_num = self.bone_index_seq.len() as u32;
    }

    pub fn get_vertex_position_accessor(
        &self,
        fields_to_aggregate: &mut GLTFFieldsToAggregate,
        ct: Option<&CoordTransform>,
    ) -> usize {
        let mut vertex_position_buffer_data = vec![];

        let buffer_index = fields_to_aggregate.buffer.len();
        let buffer_view_index = fields_to_aggregate.buffer_view.len();
        let accessor_index = fields_to_aggregate.accessor.len();

        for vertex in &self.vertex_seq {
            let pos = [vertex.0.x, vertex.0.y, vertex.0.z];
            let pos = if let Some(ct) = ct {
                ct.position(pos)
            } else {
                pos
            };
            vertex_position_buffer_data.extend_from_slice(&pos[0].to_le_bytes());
            vertex_position_buffer_data.extend_from_slice(&pos[1].to_le_bytes());
            vertex_position_buffer_data.extend_from_slice(&pos[2].to_le_bytes());
        }

        let vertex_position_buffer = gltf::json::Buffer {
            byte_length: USize64(vertex_position_buffer_data.len() as u64),
            extensions: None,
            extras: None,
            name: Some("vertex_position_buffer".to_string()),
            uri: Some(format!(
                "data:application/octet-stream;base64,{}",
                BASE64_STANDARD.encode(&vertex_position_buffer_data)
            )),
        };

        let mut min_x = f32::MAX;
        let mut min_y = f32::MAX;
        let mut min_z = f32::MAX;

        let mut max_x = f32::MIN;
        let mut max_y = f32::MIN;
        let mut max_z = f32::MIN;

        for vertex in &self.vertex_seq {
            let v = [vertex.0.x, vertex.0.y, vertex.0.z];
            let v = if let Some(ct) = ct { ct.position(v) } else { v };

            if v[0] < min_x {
                min_x = v[0];
            }
            if v[1] < min_y {
                min_y = v[1];
            }
            if v[2] < min_z {
                min_z = v[2];
            }
            if v[0] > max_x {
                max_x = v[0];
            }
            if v[1] > max_y {
                max_y = v[1];
            }
            if v[2] > max_z {
                max_z = v[2];
            }
        }

        fields_to_aggregate.buffer.push(vertex_position_buffer);

        let vertex_position_buffer_view = gltf::json::buffer::View {
            buffer: Index::new(buffer_index as u32),
            byte_length: USize64(vertex_position_buffer_data.len() as u64),
            byte_offset: Some(USize64(0)),
            target: Some(gltf::json::validation::Checked::Valid(
                gltf::buffer::Target::ArrayBuffer,
            )),
            byte_stride: None,
            extensions: None,
            extras: None,
            name: Some("vertex_position_buffer".to_string()),
        };

        fields_to_aggregate
            .buffer_view
            .push(vertex_position_buffer_view);

        let accessor = Accessor {
            buffer_view: Some(Index::new(buffer_view_index as u32)),
            byte_offset: Some(USize64(0)),
            component_type: gltf::json::validation::Checked::Valid(GenericComponentType(
                ComponentType::F32,
            )),
            count: USize64(self.vertex_seq.len() as u64),
            extensions: None,
            extras: None,
            max: Some(json!([max_x, max_y, max_z])),
            min: Some(json!([min_x, min_y, min_z])),
            name: Some("vertex_position_accessor".to_string()),
            type_: gltf::json::validation::Checked::Valid(gltf::json::accessor::Type::Vec3),
            normalized: false,
            sparse: None,
        };

        fields_to_aggregate.accessor.push(accessor);
        accessor_index
    }

    pub fn get_vertex_normal_accessor(
        &self,
        fields_to_aggregate: &mut GLTFFieldsToAggregate,
        ct: Option<&CoordTransform>,
    ) -> usize {
        let mut vertex_normal_buffer_data = vec![];

        let buffer_index = fields_to_aggregate.buffer.len();
        let buffer_view_index = fields_to_aggregate.buffer_view.len();
        let accessor_index = fields_to_aggregate.accessor.len();

        for normal in &self.normal_seq {
            let n = [normal.0.x, normal.0.y, normal.0.z];
            let n = if let Some(ct) = ct { ct.normal(n) } else { n };
            vertex_normal_buffer_data.extend_from_slice(&n[0].to_le_bytes());
            vertex_normal_buffer_data.extend_from_slice(&n[1].to_le_bytes());
            vertex_normal_buffer_data.extend_from_slice(&n[2].to_le_bytes());
        }

        let vertex_normal_buffer = gltf::json::Buffer {
            byte_length: USize64(vertex_normal_buffer_data.len() as u64),
            extensions: None,
            extras: None,
            name: Some("vertex_normal_buffer".to_string()),
            uri: Some(format!(
                "data:application/octet-stream;base64,{}",
                BASE64_STANDARD.encode(&vertex_normal_buffer_data)
            )),
        };

        fields_to_aggregate.buffer.push(vertex_normal_buffer);

        let vertex_normal_buffer_view = gltf::json::buffer::View {
            buffer: Index::new(buffer_index as u32),
            byte_length: USize64(vertex_normal_buffer_data.len() as u64),
            byte_offset: Some(USize64(0)),
            target: Some(gltf::json::validation::Checked::Valid(
                gltf::buffer::Target::ArrayBuffer,
            )),
            byte_stride: None,
            extensions: None,
            extras: None,
            name: Some("vertex_normal_buffer".to_string()),
        };

        fields_to_aggregate
            .buffer_view
            .push(vertex_normal_buffer_view);

        let vertex_normal_accessor = Accessor {
            buffer_view: Some(Index::new(buffer_view_index as u32)),
            byte_offset: Some(USize64(0)),
            component_type: gltf::json::validation::Checked::Valid(GenericComponentType(
                ComponentType::F32,
            )),
            count: USize64(self.normal_seq.len() as u64),
            extensions: None,
            extras: None,
            max: None,
            min: None,
            name: Some("vertex_normal_accessor".to_string()),
            type_: gltf::json::validation::Checked::Valid(gltf::json::accessor::Type::Vec3),
            normalized: false,
            sparse: None,
        };

        fields_to_aggregate.accessor.push(vertex_normal_accessor);

        accessor_index
    }

    pub fn get_vertex_texcoord_accessor(
        &self,
        fields_to_aggregate: &mut GLTFFieldsToAggregate,
        texcoord_index: usize,
    ) -> usize {
        let mut texcoord_buffer_data = vec![];

        for texcoord in &self.texcoord_seq[texcoord_index] {
            texcoord_buffer_data.extend_from_slice(&texcoord.0.x.to_le_bytes());
            texcoord_buffer_data.extend_from_slice(&texcoord.0.y.to_le_bytes());
        }

        let buffer_index = fields_to_aggregate.buffer.len();
        let buffer_view_index = fields_to_aggregate.buffer_view.len();
        let accessor_index = fields_to_aggregate.accessor.len();

        let texcoord_buffer = gltf::json::Buffer {
            byte_length: USize64(texcoord_buffer_data.len() as u64),
            extensions: None,
            extras: None,
            name: Some("texcoord_buffer".to_string()),
            uri: Some(format!(
                "data:application/octet-stream;base64,{}",
                BASE64_STANDARD.encode(&texcoord_buffer_data)
            )),
        };

        fields_to_aggregate.buffer.push(texcoord_buffer);

        let texcoord_buffer_view = gltf::json::buffer::View {
            buffer: Index::new(buffer_index as u32),
            byte_length: USize64(texcoord_buffer_data.len() as u64),
            byte_offset: Some(USize64(0)),
            target: Some(gltf::json::validation::Checked::Valid(
                gltf::buffer::Target::ArrayBuffer,
            )),
            byte_stride: None,
            extensions: None,
            extras: None,
            name: Some("texcoord_buffer".to_string()),
        };

        fields_to_aggregate.buffer_view.push(texcoord_buffer_view);

        let texcoord_accessor = Accessor {
            buffer_view: Some(Index::new(buffer_view_index as u32)),
            byte_offset: Some(USize64(0)),
            component_type: gltf::json::validation::Checked::Valid(GenericComponentType(
                ComponentType::F32,
            )),
            count: USize64(self.texcoord_seq[texcoord_index].len() as u64),
            extensions: None,
            extras: None,
            max: None,
            min: None,
            name: Some("texcoord_accessor".to_string()),
            type_: gltf::json::validation::Checked::Valid(gltf::json::accessor::Type::Vec2),
            normalized: false,
            sparse: None,
        };

        fields_to_aggregate.accessor.push(texcoord_accessor);

        accessor_index
    }

    pub fn get_vertex_index_accessor(
        &self,
        fields_to_aggregate: &mut GLTFFieldsToAggregate,
        ct: Option<&CoordTransform>,
    ) -> usize {
        let mut indices_buffer_data = vec![];
        let buffer_index = fields_to_aggregate.buffer.len();
        let buffer_view_index = fields_to_aggregate.buffer_view.len();
        let accessor_index = fields_to_aggregate.accessor.len();

        // Winding reversal: the Y↔Z swap (det=-1) flips winding,
        // so reverse_indices() restores correct CCW front faces.
        let mut indices: Vec<u32> = self.index_seq.clone();
        if let Some(ct) = ct {
            ct.reverse_indices(&mut indices);
        }

        for index in &indices {
            indices_buffer_data.extend_from_slice(&index.to_le_bytes());
        }

        let indices_buffer = gltf::json::Buffer {
            byte_length: USize64(indices_buffer_data.len() as u64),
            extensions: None,
            extras: None,
            name: Some("indices_buffer".to_string()),
            uri: Some(format!(
                "data:application/octet-stream;base64,{}",
                BASE64_STANDARD.encode(&indices_buffer_data)
            )),
        };

        fields_to_aggregate.buffer.push(indices_buffer);

        let indices_buffer_view = gltf::json::buffer::View {
            buffer: Index::new(buffer_index as u32),
            byte_length: USize64(indices_buffer_data.len() as u64),
            byte_offset: Some(USize64(0)),
            target: Some(gltf::json::validation::Checked::Valid(
                gltf::buffer::Target::ElementArrayBuffer,
            )),
            byte_stride: None,
            extensions: None,
            extras: None,
            name: Some("indices_buffer".to_string()),
        };

        fields_to_aggregate.buffer_view.push(indices_buffer_view);

        let indices_accessor = Accessor {
            buffer_view: Some(Index::new(buffer_view_index as u32)),
            byte_offset: Some(USize64(0)),
            component_type: gltf::json::validation::Checked::Valid(GenericComponentType(
                ComponentType::U32,
            )),
            count: USize64(self.index_seq.len() as u64),
            extensions: None,
            extras: None,
            max: None,
            min: None,
            name: Some("indices_accessor".to_string()),
            normalized: false,
            sparse: None,
            type_: gltf::json::validation::Checked::Valid(gltf::json::accessor::Type::Scalar),
        };

        fields_to_aggregate.accessor.push(indices_accessor);

        accessor_index
    }

    pub fn get_vertex_color_accessor(
        &self,
        fields_to_aggregate: &mut GLTFFieldsToAggregate,
    ) -> usize {
        let mut vertex_color_buffer_data = vec![];
        let buffer_index = fields_to_aggregate.buffer.len();
        let buffer_view_index = fields_to_aggregate.buffer_view.len();
        let accessor_index = fields_to_aggregate.accessor.len();

        for color in &self.vercol_seq {
            let r = (color & 0xFF) as f32 / 255.0;
            let g = ((color >> 8) & 0xFF) as f32 / 255.0;
            let b = ((color >> 16) & 0xFF) as f32 / 255.0;
            let a = ((color >> 24) & 0xFF) as f32 / 255.0;

            vertex_color_buffer_data.extend_from_slice(&r.to_le_bytes());
            vertex_color_buffer_data.extend_from_slice(&g.to_le_bytes());
            vertex_color_buffer_data.extend_from_slice(&b.to_le_bytes());
            vertex_color_buffer_data.extend_from_slice(&a.to_le_bytes());
        }

        let vertex_color_buffer = gltf::json::Buffer {
            byte_length: USize64(vertex_color_buffer_data.len() as u64),
            extensions: None,
            extras: None,
            name: Some("vertex_color_buffer".to_string()),
            uri: Some(format!(
                "data:application/octet-stream;base64,{}",
                BASE64_STANDARD.encode(&vertex_color_buffer_data)
            )),
        };

        fields_to_aggregate.buffer.push(vertex_color_buffer);

        let vertex_color_buffer_view = gltf::json::buffer::View {
            buffer: Index::new(buffer_index as u32),
            byte_length: USize64(vertex_color_buffer_data.len() as u64),
            byte_offset: Some(USize64(0)),
            target: Some(gltf::json::validation::Checked::Valid(
                gltf::buffer::Target::ArrayBuffer,
            )),
            byte_stride: None,
            extensions: None,
            extras: None,
            name: Some("vertex_color_buffer".to_string()),
        };

        fields_to_aggregate
            .buffer_view
            .push(vertex_color_buffer_view);

        let vertex_color_accessor = Accessor {
            buffer_view: Some(Index::new(buffer_view_index as u32)),
            byte_offset: Some(USize64(0)),
            component_type: gltf::json::validation::Checked::Valid(GenericComponentType(
                ComponentType::F32,
            )),
            count: USize64(self.vercol_seq.len() as u64),
            extensions: None,
            extras: None,
            max: None,
            min: None,
            name: Some("vertex_color_accessor".to_string()),
            type_: gltf::json::validation::Checked::Valid(gltf::json::accessor::Type::Vec4),
            normalized: false,
            sparse: None,
        };

        fields_to_aggregate.accessor.push(vertex_color_accessor);

        accessor_index
    }

    fn get_joint_and_weight_accessors(
        &self,
        fields_to_aggregate: &mut GLTFFieldsToAggregate,
    ) -> (usize, usize) {
        fn decode_indexd(indexd: u32) -> [u8; 4] {
            [
                (indexd & 0xFF) as u8,
                ((indexd >> 8) & 0xFF) as u8,
                ((indexd >> 16) & 0xFF) as u8,
                ((indexd >> 24) & 0xFF) as u8,
            ]
        }

        let (joint_indices, weights): (Vec<[u16; 4]>, Vec<[f32; 4]>) = self
            .blend_seq
            .iter()
            .map(|blend| {
                let indices = blend.indexd.to_le_bytes();
                let mut joint_indices =
                    indices.map(|idx| *self.bone_index_seq.get(idx as usize).unwrap() as u16);
                let weights = blend.weight;
                joint_indices.iter_mut().enumerate().for_each(|(idx, j)| {
                    if weights[idx] == 0.0 {
                        *j = 0;
                    }
                });

                (joint_indices, weights)
            })
            .unzip();

        let mut joint_indices_buffer_data = vec![];
        let mut weights_buffer_data = vec![];

        let mut vertex_num = 0;

        for indices in &joint_indices {
            vertex_num += 1;
            joint_indices_buffer_data.extend_from_slice(&indices[0].to_le_bytes());
            joint_indices_buffer_data.extend_from_slice(&indices[1].to_le_bytes());
            joint_indices_buffer_data.extend_from_slice(&indices[2].to_le_bytes());
            joint_indices_buffer_data.extend_from_slice(&indices[3].to_le_bytes());
        }

        vertex_num = 0;
        for weight in &weights {
            vertex_num += 1;
            weights_buffer_data.extend_from_slice(&weight[0].to_le_bytes());
            weights_buffer_data.extend_from_slice(&weight[1].to_le_bytes());
            weights_buffer_data.extend_from_slice(&weight[2].to_le_bytes());
            weights_buffer_data.extend_from_slice(&weight[3].to_le_bytes());
        }

        let joint_indices_buffer_index = fields_to_aggregate.buffer.len();
        let joint_indices_buffer_view_index = fields_to_aggregate.buffer_view.len();
        let joint_indices_accessor_index = fields_to_aggregate.accessor.len();

        let joint_indices_buffer = gltf::json::Buffer {
            byte_length: USize64(joint_indices_buffer_data.len() as u64),
            extensions: None,
            extras: None,
            name: Some("joint_indices_buffer".to_string()),
            uri: Some(format!(
                "data:application/octet-stream;base64,{}",
                BASE64_STANDARD.encode(&joint_indices_buffer_data)
            )),
        };

        fields_to_aggregate.buffer.push(joint_indices_buffer);

        let joint_indices_buffer_view = gltf::json::buffer::View {
            buffer: Index::new(joint_indices_buffer_index as u32),
            byte_length: USize64(joint_indices_buffer_data.len() as u64),
            byte_offset: Some(USize64(0)),
            target: Some(gltf::json::validation::Checked::Valid(
                gltf::buffer::Target::ArrayBuffer,
            )),
            byte_stride: None,
            extensions: None,
            extras: None,
            name: Some("joint_indices_buffer".to_string()),
        };

        fields_to_aggregate
            .buffer_view
            .push(joint_indices_buffer_view);

        let joint_indices_accessor = Accessor {
            buffer_view: Some(Index::new(joint_indices_buffer_view_index as u32)),
            byte_offset: Some(USize64(0)),
            component_type: gltf::json::validation::Checked::Valid(GenericComponentType(
                ComponentType::U16,
            )),
            count: USize64(joint_indices.len() as u64),
            extensions: None,
            extras: None,
            max: None,
            min: None,
            name: Some("joint_indices_accessor".to_string()),
            type_: gltf::json::validation::Checked::Valid(gltf::json::accessor::Type::Vec4),
            normalized: false,
            sparse: None,
        };

        fields_to_aggregate.accessor.push(joint_indices_accessor);

        let weights_buffer_index = fields_to_aggregate.buffer.len();
        let weights_buffer_view_index = fields_to_aggregate.buffer_view.len();
        let weights_accessor_index = fields_to_aggregate.accessor.len();

        let weights_buffer = gltf::json::Buffer {
            byte_length: USize64(weights_buffer_data.len() as u64),
            extensions: None,
            extras: None,
            name: Some("weights_buffer".to_string()),
            uri: Some(format!(
                "data:application/octet-stream;base64,{}",
                BASE64_STANDARD.encode(&weights_buffer_data)
            )),
        };

        fields_to_aggregate.buffer.push(weights_buffer);

        let weights_buffer_view = gltf::json::buffer::View {
            buffer: Index::new(weights_buffer_index as u32),
            byte_length: USize64(weights_buffer_data.len() as u64),
            byte_offset: Some(USize64(0)),
            target: Some(gltf::json::validation::Checked::Valid(
                gltf::buffer::Target::ArrayBuffer,
            )),
            byte_stride: None,
            extensions: None,
            extras: None,
            name: Some("weights_buffer".to_string()),
        };

        fields_to_aggregate.buffer_view.push(weights_buffer_view);

        let weights_accessor = Accessor {
            buffer_view: Some(Index::new(weights_buffer_view_index as u32)),
            byte_offset: Some(USize64(0)),
            component_type: gltf::json::validation::Checked::Valid(GenericComponentType(
                ComponentType::F32,
            )),
            count: USize64(weights.len() as u64),
            extensions: None,
            extras: None,
            max: None,
            min: None,
            name: Some("weights_accessor".to_string()),
            type_: gltf::json::validation::Checked::Valid(gltf::json::accessor::Type::Vec4),
            normalized: false,
            sparse: None,
        };

        fields_to_aggregate.accessor.push(weights_accessor);

        (joint_indices_accessor_index, weights_accessor_index)
    }

    fn get_material_accessor(
        &self,
        project_dir: &Path,
        fields_to_aggregate: &mut GLTFFieldsToAggregate,
        materials: &Option<Vec<CharMaterialTextureInfo>>,
    ) -> usize {
        let material_seq = &materials.as_ref().unwrap()[0];
        let texture_info = &material_seq.tex_seq[0];
        let file_name = decode_texture_stem(&texture_info.file_name);
        let source_file_name = decode_texture_file_name(&texture_info.file_name);

        let texture_dirs = ["texture/character", "texture"];
        let texture_exts = ["bmp", "tga", "dds", "png", "jpg"];
        let mut image_as_png = None;
        'search: for dir in &texture_dirs {
            for ext in &texture_exts {
                let candidate = if let Some(texture_rel) = dir.strip_prefix("texture/") {
                    client_paths::asset_file(project_dir, "texture", texture_rel)
                } else {
                    client_paths::asset_dir(project_dir, "texture")
                }
                .join(&file_name)
                .with_extension(ext);
                if !candidate.exists() {
                    continue;
                }

                let Ok(raw_bytes) = std::fs::read(&candidate) else {
                    continue;
                };
                let decoded = decode_pko_texture(&raw_bytes);
                let Some(image) = decode_dds_with_alpha(&decoded) else {
                    continue;
                };
                let mut png_data = Vec::new();
                if image
                    .write_to(&mut Cursor::new(&mut png_data), image::ImageFormat::Png)
                    .is_ok()
                {
                    let texture_source_name = if source_file_name.is_empty() {
                        candidate
                            .file_name()
                            .map(|file_name| file_name.to_string_lossy().to_string())
                            .unwrap_or_else(|| format!("{file_name}.{ext}"))
                    } else {
                        source_file_name.clone()
                    };
                    image_as_png = Some((
                        png_data,
                        CharMaterialTextureInfo::pko_texture_source_extras(
                            &texture_source_name,
                            &raw_bytes,
                        ),
                    ));
                    break 'search;
                }
            }
        }
        let base_color_texture = image_as_png.map(|(image_as_png, texture_source_extras)| {
            let image_as_data_uri = format!(
                "data:image/png;base64,{}",
                BASE64_STANDARD.encode(&image_as_png)
            );

            let image = gltf::json::Image {
                name: Some(file_name.clone()),
                buffer_view: None,
                extensions: None,
                mime_type: Some(MimeType("image/png".to_string())),
                extras: texture_source_extras,
                uri: Some(image_as_data_uri),
            };

            let image_index = fields_to_aggregate.image.len();
            fields_to_aggregate.image.push(image);

            let sampler = gltf::json::texture::Sampler {
                mag_filter: Some(Checked::Valid(MagFilter::Linear)),
                min_filter: Some(Checked::Valid(texture::MinFilter::LinearMipmapLinear)),
                wrap_s: Checked::Valid(texture::WrappingMode::Repeat),
                wrap_t: Checked::Valid(texture::WrappingMode::Repeat),
                ..Default::default()
            };

            let sampler_index = fields_to_aggregate.sampler.len();
            fields_to_aggregate.sampler.push(sampler);

            let texture = gltf::json::Texture {
                name: Some(file_name.clone()),
                sampler: Some(Index::new(sampler_index as u32)),
                source: Index::new(image_index as u32),
                extensions: None,
                extras: None,
            };

            let texture_index = fields_to_aggregate.texture.len();
            fields_to_aggregate.texture.push(texture);

            texture::Info {
                index: Index::new(texture_index as u32),
                tex_coord: 0,
                extensions: None,
                extras: None,
            }
        });

        let emi = material_seq.material.emi.as_ref().unwrap();

        let material = gltf::json::Material {
            alpha_mode: Checked::Valid(match material_seq.transp_type {
                MaterialTextureInfoTransparencyType::Filter => AlphaMode::Opaque,
                MaterialTextureInfoTransparencyType::Additive => AlphaMode::Blend,
                MaterialTextureInfoTransparencyType::Additive1 => AlphaMode::Blend,
                MaterialTextureInfoTransparencyType::Additive2 => AlphaMode::Blend,
                MaterialTextureInfoTransparencyType::Additive3 => AlphaMode::Blend,
                MaterialTextureInfoTransparencyType::Subtractive => AlphaMode::Blend,
                MaterialTextureInfoTransparencyType::Subtractive1 => AlphaMode::Blend,
                MaterialTextureInfoTransparencyType::Subtractive2 => AlphaMode::Blend,
                MaterialTextureInfoTransparencyType::Subtractive3 => AlphaMode::Blend,
            }),
            pbr_metallic_roughness: PbrMetallicRoughness {
                base_color_factor: PbrBaseColorFactor(material_seq.material.dif.to_slice()),
                base_color_texture,
                metallic_factor: StrengthFactor(0.0),
                roughness_factor: StrengthFactor(0.0),
                metallic_roughness_texture: None,
                extensions: None,
                extras: None,
            },
            emissive_factor: EmissiveFactor([emi.r, emi.g, emi.b]),
            extras: material_seq.pko_metadata_extras(),
            ..Default::default()
        };

        let material_index = fields_to_aggregate.material.len();
        fields_to_aggregate.material.push(material);

        material_index
    }

    fn get_primitive(
        &self,
        project_dir: &Path,
        fields_to_aggregate: &mut GLTFFieldsToAggregate,
        materials: &Option<Vec<CharMaterialTextureInfo>>,
        ct: Option<&CoordTransform>,
    ) -> gltf::json::mesh::Primitive {
        let vertex_position_accessor_index =
            self.get_vertex_position_accessor(fields_to_aggregate, ct);
        let vertex_normal_accessor_index = self.get_vertex_normal_accessor(fields_to_aggregate, ct);
        let vertex_indices_accessor_index = self.get_vertex_index_accessor(fields_to_aggregate, ct);

        let material_index =
            self.get_material_accessor(project_dir, fields_to_aggregate, materials);
        let mode = match &self.header.pt_type {
            D3DPrimitiveType::TriangleList => gltf::mesh::Mode::Triangles,
            D3DPrimitiveType::TriangleStrip => gltf::mesh::Mode::TriangleStrip,
            D3DPrimitiveType::TriangleFan => gltf::mesh::Mode::TriangleFan,
            D3DPrimitiveType::LineList => gltf::mesh::Mode::Lines,
            D3DPrimitiveType::LineStrip => gltf::mesh::Mode::LineStrip,
            D3DPrimitiveType::PointList => gltf::mesh::Mode::Points,

            _ => gltf::mesh::Mode::Triangles,
        };

        let mut attributes = BTreeMap::from([
            (
                Checked::Valid(Semantic::Positions),
                Index::new(vertex_position_accessor_index as u32),
            ),
            (
                Checked::Valid(Semantic::Normals),
                Index::new(vertex_normal_accessor_index as u32),
            ),
        ]);

        if !self.vercol_seq.is_empty() {
            attributes.insert(
                Checked::Valid(Semantic::Colors(0)),
                Index::new(self.get_vertex_color_accessor(fields_to_aggregate) as u32),
            );
        }

        for i in 0..self.texcoord_seq.len() {
            if self.texcoord_seq[i].is_empty() {
                continue;
            }

            attributes.insert(
                Checked::Valid(Semantic::TexCoords(i as u32)),
                Index::new(self.get_vertex_texcoord_accessor(fields_to_aggregate, i) as u32),
            );
        }

        let (joint_indices_accessor_index, weights_accessor_index) =
            self.get_joint_and_weight_accessors(fields_to_aggregate);

        attributes.insert(
            Checked::Valid(Semantic::Joints(0)),
            Index::new(joint_indices_accessor_index as u32),
        );

        attributes.insert(
            Checked::Valid(Semantic::Weights(0)),
            Index::new(weights_accessor_index as u32),
        );

        gltf::json::mesh::Primitive {
            attributes,
            extensions: None,
            extras: self.pko_metadata_extras(ct),
            indices: Some(Index::new(vertex_indices_accessor_index as u32)),
            material: Some(Index::new(material_index as u32)),
            mode: Checked::Valid(mode),
            targets: None,
        }
    }

    pub fn get_gltf_primitive(
        &self,
        project_dir: &Path,
        fields_to_aggregate: &mut GLTFFieldsToAggregate,
        materials: &Option<Vec<CharMaterialTextureInfo>>,
        ct: Option<&CoordTransform>,
    ) -> gltf::json::mesh::Primitive {
        self.get_primitive(project_dir, fields_to_aggregate, materials, ct)
    }

    fn add_node_to_hierarchy(
        doc: &gltf::Document,
        node: &gltf::Node,
        hierarchy: &mut Vec<(u32, u32)>,
    ) {
        let skin = doc.skins().nth(0).unwrap();
        let node_index_in_skin = skin
            .joints()
            .position(|n| n.index() == node.index())
            .unwrap();
        hierarchy.push((node_index_in_skin as u32, node.index() as u32));

        if node.children().len() > 0 {
            for child in node.children() {
                let extras = child.extras();
                if extras.is_some() {
                    let extras = extras.as_ref().unwrap();
                    let extras_json = extras.get();
                    if extras_json.contains("dummy") {
                        continue;
                    }
                }

                Self::add_node_to_hierarchy(doc, &child, hierarchy);
            }
        }
    }

    fn get_reordered_bone_hierarchy(doc: &gltf::Document) -> Vec<(u32, u32)> {
        let mut hierarchy = vec![];
        let skin = doc.skins().nth(0).unwrap();
        let root_bone = skin
            .joints()
            .filter(|n| {
                let parent = skin
                    .joints()
                    .find(|p| p.children().any(|c| c.index() == n.index()));

                parent.is_none()
            })
            .collect::<Vec<gltf::Node>>();

        for (idx, node) in root_bone.iter().enumerate() {
            Self::add_node_to_hierarchy(doc, node, &mut hierarchy);
        }

        hierarchy
    }

    pub fn from_gltf(
        doc: &gltf::Document,
        buffers: &Vec<gltf::buffer::Data>,
        _images: &Vec<gltf::image::Data>,
        _bone_file: &crate::animation::character::LwBoneFile,
    ) -> anyhow::Result<Self> {
        let mut mesh = CharacterMeshInfo {
            blend_seq: vec![],
            bone_index_seq: vec![],
            header: CharacterInfoMeshHeader {
                fvf: 4376,
                pt_type: D3DPrimitiveType::TriangleList,
                ..Default::default()
            },
            index_seq: vec![],
            normal_seq: vec![],
            subset_seq: vec![],
            texcoord_seq: [vec![], vec![], vec![], vec![]],
            vertex_element_seq: vec![D3DVertexElement9::default(); 6],
            vertex_seq: vec![],
            vercol_seq: vec![],
        };

        let mut joint_seq_u16: Vec<[u16; 4]> = vec![]; // LAB bone positions from glTF JOINTS_0
        let mut weight_seq: Vec<[f32; 4]> = vec![];
        let mut pko_metadata: Option<PkoMeshMetadata> = None;

        for gltf_mesh in doc.meshes() {
            for primitive in gltf_mesh.primitives() {
                if pko_metadata.is_none() {
                    pko_metadata = Self::pko_metadata_from_primitive(&primitive);
                }
                let coordinate_restore = Self::primitive_needs_pko_coordinate_restore(&primitive)
                    .then(CoordTransform::new);
                let coordinate_restore = coordinate_restore.as_ref();

                let vertex_start = mesh.vertex_seq.len();
                mesh.read_primitive_vertex_streams(
                    &primitive,
                    buffers,
                    coordinate_restore,
                    &mut joint_seq_u16,
                    &mut weight_seq,
                )?;
                let primitive_vertex_count = mesh.vertex_seq.len() - vertex_start;

                mesh.index_seq = read_primitive_indices(
                    &primitive,
                    buffers,
                    primitive_vertex_count,
                    coordinate_restore,
                )?;
            }
        }

        // BUG #3 FIX: bone_index_seq must contain LAB bone array indices, not enumerate indices.
        // The game engine does: bone_rtm[bone_index_seq[i]], so bone_index_seq values must be
        // valid indices into the LAB bone array.
        //
        // CRITICAL: joint_seq_u16 (from JOINTS_0 accessor) contains LAB bone array positions (u16 values),
        // NOT skin joint positions! This is because the export (line 748) writes:
        //   joint_indices = indices.map(|idx| *self.bone_index_seq.get(idx as usize).unwrap() as u16)
        // So we need to reverse that: convert LAB bone positions back to bone_index_seq indices.

        // Step 1: Find all unique LAB bone positions that are referenced by the mesh
        // Include all bones that appear in joint data, even if their weight is 0
        // (the game may still reference them)
        let mut lab_bones_in_order = Vec::new();
        let mut seen_bones = HashMap::new();
        for joints in joint_seq_u16.iter() {
            for &lab_bone_pos in joints.iter() {
                if !seen_bones.contains_key(&lab_bone_pos) {
                    lab_bones_in_order.push(lab_bone_pos as u32);
                    seen_bones.insert(lab_bone_pos, true);
                }
            }
        }

        // Step 2: Prefer the original PKO bone order from extras when this glTF
        // came from a PKO export; otherwise fall back to first-reference order.
        let bone_index_seq = Self::pko_bone_index_seq(&lab_bones_in_order, pko_metadata.as_ref());

        // Build reverse mapping: LAB bone position -> bone_index_seq index
        let mut lab_bone_pos_to_bone_seq_idx = HashMap::<u32, u32>::new();
        for (bone_seq_idx, &lab_bone_pos) in bone_index_seq.iter().enumerate() {
            lab_bone_pos_to_bone_seq_idx.insert(lab_bone_pos, bone_seq_idx as u32);
        }

        // Step 3: Convert joint_seq_u16 from LAB bone positions to bone_index_seq indices
        // and pack them into blend_seq
        for (vert_idx, joints_u16) in joint_seq_u16.iter().enumerate() {
            let mut joints_u8 = [0u8; 4];
            for (joint_idx, &lab_bone_pos) in joints_u16.iter().enumerate() {
                if let Some(&bone_seq_idx) =
                    lab_bone_pos_to_bone_seq_idx.get(&(lab_bone_pos as u32))
                {
                    joints_u8[joint_idx] = bone_seq_idx as u8;
                } else {
                    // This happens when weight is 0.0 - just use 0
                    joints_u8[joint_idx] = 0;
                }
            }

            // Pack 4 u8 indices into u32 (little-endian)
            let indexd = u32::from_le_bytes(joints_u8);

            mesh.blend_seq.push(CharacterMeshBlendInfo {
                indexd,
                weight: weight_seq[vert_idx],
            });
        }

        mesh.bone_index_seq = bone_index_seq;

        // for now, just inserting the default "subset"
        // need to figure out how to differentiate between multiple subsets in the same LGO
        // vs multiple LGO parts
        // TODO:
        mesh.subset_seq.push(CharacterMeshSubsetInfo {
            min_index: 0,
            start_index: 0,
            vertex_num: mesh.vertex_seq.len() as u32,

            // each "PRIMITIVE" is a triangle
            // 3 indices together form a triangle, so we divide the number of indices with
            // 3 to get the number of primitives
            primitive_num: (mesh.index_seq.len() / 3) as u32,
        });

        if !mesh.vercol_seq.is_empty() {
            mesh.header.fvf |= D3DFVF_DIFFUSE;
        }

        mesh.header.bone_index_num = mesh.bone_index_seq.len() as u32;
        mesh.header.vertex_num = mesh.vertex_seq.len() as u32;
        mesh.header.index_num = mesh.index_seq.len() as u32;
        mesh.header.subset_num = 1;
        mesh.header.bone_infl_factor = 2;

        // Build vertex element sequence based on FVF and data present
        // D3DDECLTYPE values: FLOAT1=0, FLOAT2=1, FLOAT3=2, FLOAT4=3, D3DCOLOR/UBYTE4=4
        // D3DDECLUSAGE values: POSITION=0, BLENDWEIGHT=1, BLENDINDICES=2, NORMAL=3, COLOR=10, TEXCOORD=5
        let mut vertex_elements = vec![];
        let mut offset: u16 = 0;

        // Position (always present): FLOAT3 at offset 0
        vertex_elements.push(D3DVertexElement9 {
            stream: 0,
            offset,
            _type: 2, // D3DDECLTYPE_FLOAT3
            method: 0,
            usage: 0, // D3DDECLUSAGE_POSITION
            usage_index: 0,
        });
        offset += 12; // 3 floats * 4 bytes

        // Blend weights (if skinned): FLOAT4
        if !mesh.blend_seq.is_empty() {
            vertex_elements.push(D3DVertexElement9 {
                stream: 0,
                offset,
                _type: 3, // D3DDECLTYPE_FLOAT4
                method: 0,
                usage: 1, // D3DDECLUSAGE_BLENDWEIGHT
                usage_index: 0,
            });
            offset += 16; // 4 floats * 4 bytes

            // Blend indices: UBYTE4
            vertex_elements.push(D3DVertexElement9 {
                stream: 0,
                offset,
                _type: 4, // D3DDECLTYPE_UBYTE4 / D3DCOLOR
                method: 0,
                usage: 2, // D3DDECLUSAGE_BLENDINDICES
                usage_index: 0,
            });
            offset += 4; // 4 bytes
        }

        // Normal (if present): FLOAT3
        if !mesh.normal_seq.is_empty() {
            vertex_elements.push(D3DVertexElement9 {
                stream: 0,
                offset,
                _type: 2, // D3DDECLTYPE_FLOAT3
                method: 0,
                usage: 3, // D3DDECLUSAGE_NORMAL
                usage_index: 0,
            });
            offset += 12; // 3 floats * 4 bytes
        }

        // Diffuse color (if present): D3DCOLOR
        if !mesh.vercol_seq.is_empty() {
            vertex_elements.push(D3DVertexElement9 {
                stream: 0,
                offset,
                _type: 4, // D3DDECLTYPE_D3DCOLOR
                method: 0,
                usage: 10, // D3DDECLUSAGE_COLOR
                usage_index: 0,
            });
            offset += 4;
        }

        // Texcoord (if present): FLOAT2
        if !mesh.texcoord_seq[0].is_empty() {
            vertex_elements.push(D3DVertexElement9 {
                stream: 0,
                offset,
                _type: 1, // D3DDECLTYPE_FLOAT2
                method: 0,
                usage: 5, // D3DDECLUSAGE_TEXCOORD
                usage_index: 0,
            });
        }

        // D3DDECL_END
        vertex_elements.push(D3DVertexElement9 {
            stream: 0xFF,
            offset: 0,
            _type: 17, // D3DDECLTYPE_UNUSED (D3DDECL_END)
            method: 0,
            usage: 0,
            usage_index: 0,
        });

        mesh.vertex_element_seq = vertex_elements;
        mesh.header.vertex_element_num = mesh.vertex_element_seq.len() as u32;
        mesh.apply_pko_metadata(pko_metadata.as_ref());

        Ok(mesh)
    }

    /// Import a specific primitive from a glTF document
    /// This is used for multi-part models where each primitive becomes a separate LGO file
    pub fn from_gltf_primitive(
        doc: &gltf::Document,
        buffers: &Vec<gltf::buffer::Data>,
        _images: &Vec<gltf::image::Data>,
        _bone_file: &crate::animation::character::LwBoneFile,
        primitive_index: usize,
    ) -> anyhow::Result<Self> {
        let mut mesh = CharacterMeshInfo {
            blend_seq: vec![],
            bone_index_seq: vec![],
            header: CharacterInfoMeshHeader {
                fvf: 4376,
                pt_type: D3DPrimitiveType::TriangleList,
                ..Default::default()
            },
            index_seq: vec![],
            normal_seq: vec![],
            subset_seq: vec![],
            texcoord_seq: [vec![], vec![], vec![], vec![]],
            vertex_element_seq: vec![],
            vertex_seq: vec![],
            vercol_seq: vec![],
        };

        let mut joint_seq_u16: Vec<[u16; 4]> = vec![];
        let mut weight_seq: Vec<[f32; 4]> = vec![];

        // Find the specific primitive
        let mut current_primitive_idx = 0;
        let mut found_primitive = None;

        for gltf_mesh in doc.meshes() {
            for primitive in gltf_mesh.primitives() {
                if current_primitive_idx == primitive_index {
                    found_primitive = Some(primitive);
                    break;
                }
                current_primitive_idx += 1;
            }
            if found_primitive.is_some() {
                break;
            }
        }

        let primitive = found_primitive.ok_or_else(|| {
            anyhow::anyhow!(
                "Primitive index {} not found in glTF document",
                primitive_index
            )
        })?;
        let pko_metadata = Self::pko_metadata_from_primitive(&primitive);
        let coordinate_restore =
            Self::primitive_needs_pko_coordinate_restore(&primitive).then(CoordTransform::new);
        let coordinate_restore = coordinate_restore.as_ref();

        mesh.read_primitive_vertex_streams(
            &primitive,
            buffers,
            coordinate_restore,
            &mut joint_seq_u16,
            &mut weight_seq,
        )?;

        mesh.index_seq = read_primitive_indices(
            &primitive,
            buffers,
            mesh.vertex_seq.len(),
            coordinate_restore,
        )?;

        // Build bone_index_seq from joint data
        let mut lab_bones_in_order = Vec::new();
        let mut seen_bones = HashMap::new();
        for joints in joint_seq_u16.iter() {
            for &lab_bone_pos in joints.iter() {
                if !seen_bones.contains_key(&lab_bone_pos) {
                    lab_bones_in_order.push(lab_bone_pos as u32);
                    seen_bones.insert(lab_bone_pos, true);
                }
            }
        }

        let bone_index_seq = Self::pko_bone_index_seq(&lab_bones_in_order, pko_metadata.as_ref());

        let mut lab_bone_pos_to_bone_seq_idx = HashMap::<u32, u32>::new();
        for (bone_seq_idx, &lab_bone_pos) in bone_index_seq.iter().enumerate() {
            lab_bone_pos_to_bone_seq_idx.insert(lab_bone_pos, bone_seq_idx as u32);
        }

        for (vert_idx, joints_u16) in joint_seq_u16.iter().enumerate() {
            let mut joints_u8 = [0u8; 4];
            for (joint_idx, &lab_bone_pos) in joints_u16.iter().enumerate() {
                if let Some(&bone_seq_idx) =
                    lab_bone_pos_to_bone_seq_idx.get(&(lab_bone_pos as u32))
                {
                    joints_u8[joint_idx] = bone_seq_idx as u8;
                } else {
                    joints_u8[joint_idx] = 0;
                }
            }

            let indexd = u32::from_le_bytes(joints_u8);

            mesh.blend_seq.push(CharacterMeshBlendInfo {
                indexd,
                weight: weight_seq[vert_idx],
            });
        }

        mesh.bone_index_seq = bone_index_seq;

        mesh.subset_seq.push(CharacterMeshSubsetInfo {
            min_index: 0,
            start_index: 0,
            vertex_num: mesh.vertex_seq.len() as u32,
            primitive_num: (mesh.index_seq.len() / 3) as u32,
        });

        if !mesh.vercol_seq.is_empty() {
            mesh.header.fvf |= D3DFVF_DIFFUSE;
        }

        mesh.header.bone_index_num = mesh.bone_index_seq.len() as u32;
        mesh.header.vertex_num = mesh.vertex_seq.len() as u32;
        mesh.header.index_num = mesh.index_seq.len() as u32;
        mesh.header.subset_num = 1;
        mesh.header.bone_infl_factor = 2;

        // Build vertex element sequence
        let mut vertex_elements = vec![];
        let mut offset: u16 = 0;

        vertex_elements.push(D3DVertexElement9 {
            stream: 0,
            offset,
            _type: 2,
            method: 0,
            usage: 0,
            usage_index: 0,
        });
        offset += 12;

        if !mesh.blend_seq.is_empty() {
            vertex_elements.push(D3DVertexElement9 {
                stream: 0,
                offset,
                _type: 3,
                method: 0,
                usage: 1,
                usage_index: 0,
            });
            offset += 16;

            vertex_elements.push(D3DVertexElement9 {
                stream: 0,
                offset,
                _type: 4,
                method: 0,
                usage: 2,
                usage_index: 0,
            });
            offset += 4;
        }

        if !mesh.normal_seq.is_empty() {
            vertex_elements.push(D3DVertexElement9 {
                stream: 0,
                offset,
                _type: 2,
                method: 0,
                usage: 3,
                usage_index: 0,
            });
            offset += 12;
        }

        if !mesh.vercol_seq.is_empty() {
            vertex_elements.push(D3DVertexElement9 {
                stream: 0,
                offset,
                _type: 4,
                method: 0,
                usage: 10,
                usage_index: 0,
            });
            offset += 4;
        }

        if !mesh.texcoord_seq[0].is_empty() {
            vertex_elements.push(D3DVertexElement9 {
                stream: 0,
                offset,
                _type: 1,
                method: 0,
                usage: 5,
                usage_index: 0,
            });
        }

        vertex_elements.push(D3DVertexElement9 {
            stream: 0xFF,
            offset: 0,
            _type: 17, // D3DDECLTYPE_UNUSED (D3DDECL_END)
            method: 0,
            usage: 0,
            usage_index: 0,
        });

        mesh.vertex_element_seq = vertex_elements;
        mesh.header.vertex_element_num = mesh.vertex_element_seq.len() as u32;
        mesh.apply_pko_metadata(pko_metadata.as_ref());

        Ok(mesh)
    }

    /// Get the number of primitives in a glTF document (legacy - counts all primitives across all meshes)
    pub fn get_primitive_count(doc: &gltf::Document) -> usize {
        let mut count = 0;
        for mesh in doc.meshes() {
            count += mesh.primitives().count();
        }
        count
    }

    /// Get the number of meshes in a glTF document
    /// Each mesh becomes a separate LGO file (more idiomatic than counting primitives)
    pub fn get_mesh_count(doc: &gltf::Document) -> usize {
        doc.meshes().count()
    }

    /// Import a specific mesh from a glTF document (by mesh index)
    /// This is the preferred method - each mesh becomes a separate LGO file
    /// Each mesh is expected to have exactly one primitive (idiomatic glTF structure)
    pub fn from_gltf_mesh(
        doc: &gltf::Document,
        buffers: &Vec<gltf::buffer::Data>,
        images: &Vec<gltf::image::Data>,
        bone_file: &crate::animation::character::LwBoneFile,
        mesh_index: usize,
    ) -> anyhow::Result<Self> {
        let gltf_mesh = doc.meshes().nth(mesh_index).ok_or_else(|| {
            anyhow::anyhow!("Mesh index {} not found in glTF document", mesh_index)
        })?;

        // Each mesh should have exactly one primitive in our idiomatic structure
        // If there are multiple primitives, we use only the first one
        let primitive = gltf_mesh
            .primitives()
            .next()
            .ok_or_else(|| anyhow::anyhow!("Mesh {} has no primitives", mesh_index))?;

        // Reuse the existing primitive import logic
        Self::from_gltf_primitive_internal(doc, buffers, images, bone_file, primitive)
    }

    /// Internal helper to import from a specific primitive
    fn from_gltf_primitive_internal(
        _doc: &gltf::Document,
        buffers: &[gltf::buffer::Data],
        _images: &[gltf::image::Data],
        _bone_file: &crate::animation::character::LwBoneFile,
        primitive: gltf::Primitive<'_>,
    ) -> anyhow::Result<Self> {
        let mut mesh = CharacterMeshInfo {
            blend_seq: vec![],
            bone_index_seq: vec![],
            header: CharacterInfoMeshHeader {
                fvf: 4376,
                pt_type: D3DPrimitiveType::TriangleList,
                ..Default::default()
            },
            index_seq: vec![],
            normal_seq: vec![],
            subset_seq: vec![],
            texcoord_seq: [vec![], vec![], vec![], vec![]],
            vertex_element_seq: vec![],
            vertex_seq: vec![],
            vercol_seq: vec![],
        };

        let mut joint_seq_u16: Vec<[u16; 4]> = vec![];
        let mut weight_seq: Vec<[f32; 4]> = vec![];
        let pko_metadata = Self::pko_metadata_from_primitive(&primitive);
        let coordinate_restore =
            Self::primitive_needs_pko_coordinate_restore(&primitive).then(CoordTransform::new);
        let coordinate_restore = coordinate_restore.as_ref();

        mesh.read_primitive_vertex_streams(
            &primitive,
            buffers,
            coordinate_restore,
            &mut joint_seq_u16,
            &mut weight_seq,
        )?;

        mesh.index_seq = read_primitive_indices(
            &primitive,
            buffers,
            mesh.vertex_seq.len(),
            coordinate_restore,
        )?;

        // Build bone_index_seq from joint data
        let mut lab_bones_in_order = Vec::new();
        let mut seen_bones = HashMap::new();
        for joints in joint_seq_u16.iter() {
            for &lab_bone_pos in joints.iter() {
                if !seen_bones.contains_key(&lab_bone_pos) {
                    lab_bones_in_order.push(lab_bone_pos as u32);
                    seen_bones.insert(lab_bone_pos, true);
                }
            }
        }

        let bone_index_seq = Self::pko_bone_index_seq(&lab_bones_in_order, pko_metadata.as_ref());

        let mut lab_bone_pos_to_bone_seq_idx = HashMap::<u32, u32>::new();
        for (bone_seq_idx, &lab_bone_pos) in bone_index_seq.iter().enumerate() {
            lab_bone_pos_to_bone_seq_idx.insert(lab_bone_pos, bone_seq_idx as u32);
        }

        for (vert_idx, joints_u16) in joint_seq_u16.iter().enumerate() {
            let mut joints_u8 = [0u8; 4];
            for (joint_idx, &lab_bone_pos) in joints_u16.iter().enumerate() {
                if let Some(&bone_seq_idx) =
                    lab_bone_pos_to_bone_seq_idx.get(&(lab_bone_pos as u32))
                {
                    joints_u8[joint_idx] = bone_seq_idx as u8;
                } else {
                    joints_u8[joint_idx] = 0;
                }
            }

            let indexd = u32::from_le_bytes(joints_u8);

            mesh.blend_seq.push(CharacterMeshBlendInfo {
                indexd,
                weight: weight_seq[vert_idx],
            });
        }

        mesh.bone_index_seq = bone_index_seq;

        mesh.subset_seq.push(CharacterMeshSubsetInfo {
            min_index: 0,
            start_index: 0,
            vertex_num: mesh.vertex_seq.len() as u32,
            primitive_num: (mesh.index_seq.len() / 3) as u32,
        });

        if !mesh.vercol_seq.is_empty() {
            mesh.header.fvf |= D3DFVF_DIFFUSE;
        }

        mesh.header.bone_index_num = mesh.bone_index_seq.len() as u32;
        mesh.header.vertex_num = mesh.vertex_seq.len() as u32;
        mesh.header.index_num = mesh.index_seq.len() as u32;
        mesh.header.subset_num = 1;
        mesh.header.bone_infl_factor = 2;

        // Build vertex element sequence
        let mut vertex_elements = vec![];
        let mut offset: u16 = 0;

        vertex_elements.push(D3DVertexElement9 {
            stream: 0,
            offset,
            _type: 2,
            method: 0,
            usage: 0,
            usage_index: 0,
        });
        offset += 12;

        if !mesh.blend_seq.is_empty() {
            vertex_elements.push(D3DVertexElement9 {
                stream: 0,
                offset,
                _type: 3,
                method: 0,
                usage: 1,
                usage_index: 0,
            });
            offset += 16;

            vertex_elements.push(D3DVertexElement9 {
                stream: 0,
                offset,
                _type: 4,
                method: 0,
                usage: 2,
                usage_index: 0,
            });
            offset += 4;
        }

        if !mesh.normal_seq.is_empty() {
            vertex_elements.push(D3DVertexElement9 {
                stream: 0,
                offset,
                _type: 2,
                method: 0,
                usage: 3,
                usage_index: 0,
            });
            offset += 12;
        }

        if !mesh.vercol_seq.is_empty() {
            vertex_elements.push(D3DVertexElement9 {
                stream: 0,
                offset,
                _type: 4,
                method: 0,
                usage: 10,
                usage_index: 0,
            });
            offset += 4;
        }

        if !mesh.texcoord_seq[0].is_empty() {
            vertex_elements.push(D3DVertexElement9 {
                stream: 0,
                offset,
                _type: 1,
                method: 0,
                usage: 5,
                usage_index: 0,
            });
        }

        vertex_elements.push(D3DVertexElement9 {
            stream: 0xFF,
            offset: 0,
            _type: 17, // D3DDECLTYPE_UNUSED (D3DDECL_END)
            method: 0,
            usage: 0,
            usage_index: 0,
        });

        mesh.vertex_element_seq = vertex_elements;
        mesh.header.vertex_element_num = mesh.vertex_element_seq.len() as u32;
        mesh.apply_pko_metadata(pko_metadata.as_ref());

        Ok(mesh)
    }

    /// Build a glTF primitive with only POSITION, NORMAL, TEXCOORD_0 and indices.
    /// No joints/weights/materials — used for effect model geometry where only the
    /// mesh shape is needed (textures come from the effect system, not the .lgo).
    pub fn get_geometry_only_primitive(
        &self,
        fields_to_aggregate: &mut GLTFFieldsToAggregate,
    ) -> gltf::json::mesh::Primitive {
        let pos_idx = self.get_vertex_position_accessor(fields_to_aggregate, None);
        let norm_idx = self.get_vertex_normal_accessor(fields_to_aggregate, None);
        let idx_idx = self.get_vertex_index_accessor(fields_to_aggregate, None);

        let mut attributes = BTreeMap::from([
            (
                Checked::Valid(Semantic::Positions),
                Index::new(pos_idx as u32),
            ),
            (
                Checked::Valid(Semantic::Normals),
                Index::new(norm_idx as u32),
            ),
        ]);

        if !self.texcoord_seq[0].is_empty() {
            let tc_idx = self.get_vertex_texcoord_accessor(fields_to_aggregate, 0);
            attributes.insert(
                Checked::Valid(Semantic::TexCoords(0)),
                Index::new(tc_idx as u32),
            );
        }

        if !self.blend_seq.is_empty() && !self.bone_index_seq.is_empty() {
            let (joint_indices_accessor_index, weights_accessor_index) =
                self.get_joint_and_weight_accessors(fields_to_aggregate);
            attributes.insert(
                Checked::Valid(Semantic::Joints(0)),
                Index::new(joint_indices_accessor_index as u32),
            );
            attributes.insert(
                Checked::Valid(Semantic::Weights(0)),
                Index::new(weights_accessor_index as u32),
            );
        }

        let mode = match &self.header.pt_type {
            D3DPrimitiveType::TriangleList => gltf::mesh::Mode::Triangles,
            D3DPrimitiveType::TriangleStrip => gltf::mesh::Mode::TriangleStrip,
            _ => gltf::mesh::Mode::Triangles,
        };

        gltf::json::mesh::Primitive {
            attributes,
            indices: Some(Index::new(idx_idx as u32)),
            material: None,
            mode: Checked::Valid(mode),
            targets: None,
            extensions: None,
            extras: None,
        }
    }

    pub fn get_size(&self) -> u32 {
        let header_size = std::mem::size_of::<CharacterInfoMeshHeader>();
        let ve_size = self.vertex_element_seq.len() * std::mem::size_of::<D3DVertexElement9>();
        let vert_size = self.vertex_seq.len() * std::mem::size_of::<LwVector3>();
        let norm_size = self.normal_seq.len() * std::mem::size_of::<LwVector3>();
        let tc_size: usize = self
            .texcoord_seq
            .iter()
            .map(|tc| tc.len() * std::mem::size_of::<LwVector2>())
            .sum();
        let col_size = self.vercol_seq.len() * std::mem::size_of::<u32>();
        let blend_size = self.blend_seq.len() * std::mem::size_of::<CharacterMeshBlendInfo>();
        let bone_idx_size = self.bone_index_seq.len() * std::mem::size_of::<u32>();
        let idx_size = self.index_seq.len() * std::mem::size_of::<u32>();
        let sub_size = self.subset_seq.len() * std::mem::size_of::<CharacterMeshSubsetInfo>();
        (header_size
            + ve_size
            + vert_size
            + norm_size
            + tc_size
            + col_size
            + blend_size
            + bone_idx_size
            + idx_size
            + sub_size) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::{decode_texture_stem, CharacterMeshInfo};
    use crate::animation::character::{LwBoneFile, LwBoneInfoHeader};

    fn empty_bone_file() -> LwBoneFile {
        LwBoneFile {
            version: 0,
            old_version: 0,
            header: LwBoneInfoHeader {
                bone_num: 0,
                frame_num: 0,
                dummy_num: 0,
                key_type: 0,
            },
            base_seq: Vec::new(),
            invmat_seq: Vec::new(),
            dummy_seq: Vec::new(),
            key_seq: Vec::new(),
            source_bytes: None,
            prefer_source_bytes: false,
        }
    }

    fn f32_bytes(values: &[f32]) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(values.len() * std::mem::size_of::<f32>());
        for value in values {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes
    }

    fn gltf_doc(json: &str) -> ::gltf::Document {
        let root = ::gltf::json::deserialize::from_str(json).expect("test glTF JSON should parse");
        ::gltf::Document::from_json(root).expect("test glTF document should be valid")
    }

    fn interleaved_position_normal_doc() -> (::gltf::Document, Vec<::gltf::buffer::Data>) {
        let mut buffer = Vec::new();
        for values in [
            [1.0, 2.0, 3.0],
            [0.0, 0.0, 1.0],
            [4.0, 5.0, 6.0],
            [0.0, 1.0, 0.0],
            [7.0, 8.0, 9.0],
            [1.0, 0.0, 0.0],
        ] {
            buffer.extend_from_slice(&f32_bytes(&values));
        }
        let doc = gltf_doc(
            r#"{
                "asset": { "version": "2.0" },
                "buffers": [{ "byteLength": 72 }],
                "bufferViews": [{ "buffer": 0, "byteOffset": 0, "byteLength": 72, "byteStride": 24 }],
                "accessors": [{
                    "bufferView": 0,
                    "byteOffset": 0,
                    "componentType": 5126,
                    "count": 3,
                    "type": "VEC3",
                    "min": [1.0, 2.0, 3.0],
                    "max": [7.0, 8.0, 9.0]
                }, {
                    "bufferView": 0,
                    "byteOffset": 12,
                    "componentType": 5126,
                    "count": 3,
                    "type": "VEC3"
                }],
                "meshes": [{
                    "primitives": [{
                        "attributes": { "POSITION": 0, "NORMAL": 1 },
                        "mode": 4
                    }]
                }]
            }"#,
        );
        (doc, vec![::gltf::buffer::Data(buffer)])
    }

    fn primitive_with_unused_tangents_doc() -> (::gltf::Document, Vec<::gltf::buffer::Data>) {
        let mut buffer = f32_bytes(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
        buffer.extend_from_slice(&f32_bytes(&[
            1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0,
        ]));
        let doc = gltf_doc(
            r#"{
                "asset": { "version": "2.0" },
                "buffers": [{ "byteLength": 84 }],
                "bufferViews": [
                    { "buffer": 0, "byteOffset": 0, "byteLength": 36 },
                    { "buffer": 0, "byteOffset": 36, "byteLength": 48 }
                ],
                "accessors": [{
                    "bufferView": 0,
                    "componentType": 5126,
                    "count": 3,
                    "type": "VEC3",
                    "min": [0.0, 0.0, 0.0],
                    "max": [1.0, 1.0, 0.0]
                }, {
                    "bufferView": 1,
                    "componentType": 5126,
                    "count": 3,
                    "type": "VEC4"
                }],
                "meshes": [{
                    "primitives": [{
                        "attributes": { "POSITION": 0, "TANGENT": 1 },
                        "mode": 4
                    }]
                }]
            }"#,
        );
        (doc, vec![::gltf::buffer::Data(buffer)])
    }

    #[test]
    fn decodes_gbk_texture_stem_without_utf8_panic() {
        // "测试" encoded as GBK, with an extension and null padding.
        let bytes = [0xb2, 0xe2, 0xca, 0xd4, b'.', b't', b'g', b'a', 0];
        assert_eq!(decode_texture_stem(&bytes), "测试");
    }

    #[test]
    fn imports_non_indexed_triangle_primitive_with_sequential_indices() {
        let positions = f32_bytes(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
        let doc = gltf_doc(
            r#"{
                "asset": { "version": "2.0" },
                "buffers": [{ "byteLength": 36 }],
                "bufferViews": [{ "buffer": 0, "byteOffset": 0, "byteLength": 36 }],
                "accessors": [{
                    "bufferView": 0,
                    "componentType": 5126,
                    "count": 3,
                    "type": "VEC3",
                    "min": [0.0, 0.0, 0.0],
                    "max": [1.0, 1.0, 0.0]
                }],
                "meshes": [{
                    "primitives": [{
                        "attributes": { "POSITION": 0 },
                        "mode": 4
                    }]
                }]
            }"#,
        );
        let buffers = vec![::gltf::buffer::Data(positions)];
        let images = Vec::new();
        let bone_file = empty_bone_file();

        let mesh = CharacterMeshInfo::from_gltf_primitive(&doc, &buffers, &images, &bone_file, 0)
            .expect("non-indexed triangle primitive should import");

        assert_eq!(mesh.index_seq, vec![0, 2, 1]);
        assert_eq!(mesh.header.index_num, 3);
        assert_eq!(mesh.subset_seq[0].primitive_num, 1);
    }

    #[test]
    fn imports_unsigned_byte_indices() {
        let mut buffer = f32_bytes(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
        buffer.extend_from_slice(&[2, 1, 0]);
        let doc = gltf_doc(
            r#"{
                "asset": { "version": "2.0" },
                "buffers": [{ "byteLength": 39 }],
                "bufferViews": [
                    { "buffer": 0, "byteOffset": 0, "byteLength": 36 },
                    { "buffer": 0, "byteOffset": 36, "byteLength": 3 }
                ],
                "accessors": [{
                    "bufferView": 0,
                    "componentType": 5126,
                    "count": 3,
                    "type": "VEC3",
                    "min": [0.0, 0.0, 0.0],
                    "max": [1.0, 1.0, 0.0]
                }, {
                    "bufferView": 1,
                    "componentType": 5121,
                    "count": 3,
                    "type": "SCALAR"
                }],
                "meshes": [{
                    "primitives": [{
                        "attributes": { "POSITION": 0 },
                        "indices": 1,
                        "mode": 4
                    }]
                }]
            }"#,
        );
        let buffers = vec![::gltf::buffer::Data(buffer)];
        let images = Vec::new();
        let bone_file = empty_bone_file();

        let mesh = CharacterMeshInfo::from_gltf_primitive(&doc, &buffers, &images, &bone_file, 0)
            .expect("unsigned byte indices should import");

        assert_eq!(mesh.index_seq, vec![2, 0, 1]);
        assert_eq!(mesh.header.index_num, 3);
        assert_eq!(mesh.subset_seq[0].primitive_num, 1);
    }

    #[test]
    fn imports_interleaved_vertex_attributes_with_byte_stride() {
        let (doc, buffers) = interleaved_position_normal_doc();
        let images = Vec::new();
        let bone_file = empty_bone_file();

        let mesh = CharacterMeshInfo::from_gltf_primitive(&doc, &buffers, &images, &bone_file, 0)
            .expect("interleaved vertex attributes should import");

        let positions: Vec<_> = mesh
            .vertex_seq
            .iter()
            .map(|value| value.to_slice())
            .collect();
        assert_eq!(
            positions,
            vec![[1.0, 3.0, 2.0], [4.0, 6.0, 5.0], [7.0, 9.0, 8.0]]
        );
        let normals: Vec<_> = mesh
            .normal_seq
            .iter()
            .map(|value| value.to_slice())
            .collect();
        assert_eq!(
            normals,
            vec![[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]]
        );
        assert_eq!(mesh.index_seq, vec![0, 2, 1]);
    }

    #[test]
    fn imports_primitive_with_unused_tangents() {
        let (doc, buffers) = primitive_with_unused_tangents_doc();
        let images = Vec::new();
        let bone_file = empty_bone_file();

        let mesh = CharacterMeshInfo::from_gltf_primitive(&doc, &buffers, &images, &bone_file, 0)
            .expect("unused tangents should not block character import");

        assert_eq!(mesh.vertex_seq.len(), 3);
        assert_eq!(mesh.index_seq, vec![0, 2, 1]);
    }

    #[test]
    fn imports_interleaved_vertex_attributes_with_byte_stride_from_mesh_path() {
        let (doc, buffers) = interleaved_position_normal_doc();
        let images = Vec::new();
        let bone_file = empty_bone_file();

        let mesh = CharacterMeshInfo::from_gltf_mesh(&doc, &buffers, &images, &bone_file, 0)
            .expect("mesh import should honor interleaved vertex attributes");

        let positions: Vec<_> = mesh
            .vertex_seq
            .iter()
            .map(|value| value.to_slice())
            .collect();
        assert_eq!(
            positions,
            vec![[1.0, 3.0, 2.0], [4.0, 6.0, 5.0], [7.0, 9.0, 8.0]]
        );
        assert_eq!(mesh.index_seq, vec![0, 2, 1]);
    }

    #[test]
    fn legacy_whole_document_import_ignores_unused_tangents() {
        let (doc, buffers) = primitive_with_unused_tangents_doc();
        let images = Vec::new();
        let bone_file = empty_bone_file();

        let mesh = CharacterMeshInfo::from_gltf(&doc, &buffers, &images, &bone_file)
            .expect("whole-document import should ignore unused tangents");

        assert_eq!(mesh.vertex_seq.len(), 3);
        assert_eq!(mesh.index_seq, vec![0, 2, 1]);
    }
}
