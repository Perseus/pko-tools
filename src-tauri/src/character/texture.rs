use std::{io::Seek, path::Path};

use base64::{prelude::BASE64_STANDARD, Engine};
use binrw::{binwrite, BinWrite};

use gltf::{buffer, Document};

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use crate::texture_pipeline::converter::{self, TextureConvertOptions};

use crate::{
    animation::character::{LW_INVALID_INDEX, LW_MAX_NAME},
    d3d::{D3DFormat, D3DPool},
    text_encoding,
};

fn serialize_fixed_cstr<const N: usize, S: serde::Serializer>(
    buf: &[u8; N],
    ser: S,
) -> Result<S::Ok, S::Error> {
    ser.serialize_str(&text_encoding::decode_gbk_cstr(buf))
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(into = "u32", try_from = "u32")]
#[binwrite]
#[bw(repr = u32)]
pub enum MaterialTextureInfoTransparencyType {
    #[default]
    Filter = 0,
    Additive = 1,
    Additive1 = 2,
    Additive2 = 3,
    Additive3 = 4,
    Subtractive = 5,
    Subtractive1 = 6,
    Subtractive2 = 7,
    Subtractive3 = 8,
}

impl From<MaterialTextureInfoTransparencyType> for u32 {
    fn from(v: MaterialTextureInfoTransparencyType) -> u32 {
        v as u32
    }
}

impl TryFrom<u32> for MaterialTextureInfoTransparencyType {
    type Error = String;
    fn try_from(v: u32) -> Result<Self, Self::Error> {
        match v {
            0 => Ok(Self::Filter),
            1 => Ok(Self::Additive),
            2 => Ok(Self::Additive1),
            3 => Ok(Self::Additive2),
            4 => Ok(Self::Additive3),
            5 => Ok(Self::Subtractive),
            6 => Ok(Self::Subtractive1),
            7 => Ok(Self::Subtractive2),
            8 => Ok(Self::Subtractive3),
            _ => Err(format!(
                "Invalid MaterialTextureInfoTransparencyType: {}",
                v
            )),
        }
    }
}

#[repr(u32)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
#[binwrite]
#[bw(repr = u32)]
pub enum ColorKeyType {
    None = 0,
    Color = 1,
    Pixel = 2,

    InvalidMax = 0xffffffff,
}

impl TryFrom<u32> for ColorKeyType {
    type Error = String;
    fn try_from(v: u32) -> Result<Self, Self::Error> {
        match v {
            0 => Ok(Self::None),
            1 => Ok(Self::Color),
            2 => Ok(Self::Pixel),
            0xffffffff => Ok(Self::InvalidMax),
            _ => Err(format!("Invalid ColorKeyType: {}", v)),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, BinWrite)]
pub struct ColorValue4F {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl ColorValue4F {
    pub fn to_slice(&self) -> [f32; 4] {
        [self.r, self.g, self.b, self.a]
    }

    pub fn from_slice(s: &[f32; 4]) -> Self {
        Self {
            r: s[0],
            g: s[1],
            b: s[2],
            a: s[3],
        }
    }
}

#[repr(u32)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
#[binwrite]
#[bw(repr = u32)]
pub enum TextureType {
    File = 0,
    Size = 1,
    Data = 2,
    Invalid = 0x7FFFFFFF,

    InvalidMax = 0xffffffff,
}

impl TryFrom<u32> for TextureType {
    type Error = String;
    fn try_from(v: u32) -> Result<Self, Self::Error> {
        match v {
            0 => Ok(Self::File),
            1 => Ok(Self::Size),
            2 => Ok(Self::Data),
            0x7FFFFFFF => Ok(Self::Invalid),
            0xffffffff => Ok(Self::InvalidMax),
            _ => Err(format!("Invalid TextureType: {}", v)),
        }
    }
}

#[derive(Clone, Serialize)]
pub struct CharMaterial {
    // diffuse
    // base color of the material when lit by diffuse (direct) light
    // diffuse light scatters evenly across the surface, giving the material its primary visible color
    pub dif: ColorValue4F,

    // ambient light
    // baseline level of brightness of the material when lit by ambient light
    pub amb: ColorValue4F,

    // specular
    // color of the highlights on the material when lit by specular (reflected) light
    pub spe: Option<ColorValue4F>,

    // emissive
    // color of the material when it is self-illuminated
    pub emi: Option<ColorValue4F>,

    // shininess
    // high values produce a small, concentrated highlight
    // low values produce a large, diffused highlight
    pub power: f32,
}

impl CharMaterial {
    pub fn new() -> Self {
        Self {
            dif: ColorValue4F {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
            amb: ColorValue4F {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
            spe: None,
            emi: None,
            power: 0.0,
        }
    }

    pub const fn binary_size() -> usize {
        std::mem::size_of::<f32>() * 17
    }
}

impl BinWrite for CharMaterial {
    type Args<'a> = ();

    fn write_options<W: std::io::Write + Seek>(
        &self,
        writer: &mut W,
        _endian: binrw::Endian,
        _args: Self::Args<'_>,
    ) -> binrw::BinResult<()> {
        let default_spe = ColorValue4F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        };
        let default_emi = ColorValue4F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        };

        ColorValue4F::write_le(&self.dif, writer)?;
        ColorValue4F::write_le(&self.amb, writer)?;
        ColorValue4F::write_le(self.spe.as_ref().unwrap_or(&default_spe), writer)?;
        ColorValue4F::write_le(self.emi.as_ref().unwrap_or(&default_emi), writer)?;
        f32::write_le(&self.power, writer)?;

        Ok(())
    }
}

impl TextureInfo {
    pub const fn binary_size() -> usize {
        std::mem::size_of::<u32>() * 10
            + std::mem::size_of::<LwColorValue4b>()
            + LW_MAX_NAME
            + std::mem::size_of::<u32>()
            + std::mem::size_of::<RenderStateAtom>() * 8
    }
}

impl CharMaterialTextureInfo {
    pub fn binary_size(&self) -> usize {
        let _ = self;
        std::mem::size_of::<f32>()
            + std::mem::size_of::<u32>()
            + CharMaterial::binary_size()
            + std::mem::size_of::<RenderStateAtom>() * 8
            + TextureInfo::binary_size() * 4
    }
}

// render states? dont know what this does yet
#[derive(Default, Copy, Clone, Debug, Serialize, Deserialize, BinWrite)]
pub struct RenderStateAtom {
    pub state: u32,
    pub value0: u32,
    pub value1: u32,
}

impl RenderStateAtom {
    pub fn new() -> Self {
        Self {
            state: LW_INVALID_INDEX,
            value0: 0,
            value1: 0,
        }
    }
}

#[derive(Debug, Copy, Clone, Serialize, BinWrite)]
pub struct LwColorValue4b {
    pub b: u8,
    pub g: u8,
    pub r: u8,
    pub a: u8,
}

impl LwColorValue4b {
    pub fn from_color(color: u32) -> Self {
        Self {
            b: (color & 0xff) as u8,
            g: ((color >> 8) & 0xff) as u8,
            r: ((color >> 16) & 0xff) as u8,
            a: ((color >> 24) & 0xff) as u8,
        }
    }

    pub fn to_color(&self) -> u32 {
        (self.a as u32) << 24 | (self.r as u32) << 16 | (self.g as u32) << 8 | (self.b as u32)
    }
}

#[derive(Debug, Clone, Serialize, BinWrite)]
pub struct TextureInfo {
    // texture stage? there seem to be multiple stages in lwIUtil.cpp, FN: lwPrimitiveTexLitA
    // dont fully understand the concept yet
    pub stage: u32,

    // level of texture
    // used to reduce resource utilization by reducing the level of detail the "further" away the object is
    pub level: u32,

    // dont know what this does yet
    pub usage: u32,

    // pixel format for the texture buffers
    // eg. number of bits for each color channel, number of bits for alpha channel etc.
    pub d3d_format: D3DFormat,

    // pool type for the texture buffers
    // describes where data is stored in memory and how it is managed between the CPU and GPU
    pub d3d_pool: D3DPool,

    // whether the data should be "padded" to a certain byte alignment
    // to ensure efficient data access by the CPU/GPU
    // this is done to ensure that we minimize the number of operations being performed
    // when the CPU/GPU is reading/writing data
    pub byte_alignment_flag: u32,

    // source of texture data
    pub _type: TextureType,

    // width and height of the texture
    pub width: u32,
    pub height: u32,

    // color key type
    pub colorkey_type: ColorKeyType,
    pub colorkey: LwColorValue4b,

    #[serde(serialize_with = "serialize_fixed_cstr::<64, _>")]
    pub file_name: [u8; 64],

    #[serde(skip)]
    pub data: u32,

    pub tss_set: [RenderStateAtom; 8],
}

impl TextureInfo {
    pub fn new() -> Self {
        let tss_set = [RenderStateAtom::new(); 8];

        Self {
            stage: LW_INVALID_INDEX,
            level: 0,
            usage: 0,
            d3d_format: D3DFormat::Unknown,
            d3d_pool: D3DPool::ForceDword,
            byte_alignment_flag: 0,
            // Use InvalidMax (0xffffffff) to match original LGO file format
            // for unused/uninitialized texture slots
            _type: TextureType::InvalidMax,
            width: 0,
            height: 0,
            colorkey_type: ColorKeyType::None,
            colorkey: LwColorValue4b::from_color(0),
            file_name: [0; LW_MAX_NAME],
            tss_set,
            data: 0,
        }
    }
}

#[derive(Clone, Serialize)]
pub struct CharMaterialTextureInfo {
    pub opacity: f32,
    pub transp_type: MaterialTextureInfoTransparencyType,
    pub material: CharMaterial,
    pub rs_set: [RenderStateAtom; 8],
    pub tex_seq: [TextureInfo; 4],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PkoMaterialExtras {
    pko_material: PkoMaterialMetadata,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PkoTextureSourceExtras {
    pko_texture_source: PkoTextureSourceMetadata,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PkoTextureSourceMetadata {
    file_name: String,
    data_base64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PkoMaterialMetadata {
    opacity: f32,
    transp_type: u32,
    material: PkoCharMaterialMetadata,
    rs_set: [RenderStateAtom; 8],
    tex_seq: Vec<PkoTextureInfoMetadata>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PkoCharMaterialMetadata {
    dif: [f32; 4],
    amb: [f32; 4],
    spe: Option<[f32; 4]>,
    emi: Option<[f32; 4]>,
    power: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PkoTextureInfoMetadata {
    stage: u32,
    level: u32,
    usage: u32,
    d3d_format: u32,
    d3d_pool: u32,
    byte_alignment_flag: u32,
    texture_type: u32,
    width: u32,
    height: u32,
    colorkey_type: u32,
    colorkey: u32,
    file_name: Vec<u8>,
    data: u32,
    tss_set: [RenderStateAtom; 8],
}

impl From<&CharMaterialTextureInfo> for PkoMaterialMetadata {
    fn from(material: &CharMaterialTextureInfo) -> Self {
        Self {
            opacity: material.opacity,
            transp_type: material.transp_type as u32,
            material: PkoCharMaterialMetadata {
                dif: material.material.dif.to_slice(),
                amb: material.material.amb.to_slice(),
                spe: material.material.spe.as_ref().map(ColorValue4F::to_slice),
                emi: material.material.emi.as_ref().map(ColorValue4F::to_slice),
                power: material.material.power,
            },
            rs_set: material.rs_set,
            tex_seq: material
                .tex_seq
                .iter()
                .map(|tex| PkoTextureInfoMetadata {
                    stage: tex.stage,
                    level: tex.level,
                    usage: tex.usage,
                    d3d_format: tex.d3d_format as u32,
                    d3d_pool: tex.d3d_pool as u32,
                    byte_alignment_flag: tex.byte_alignment_flag,
                    texture_type: tex._type as u32,
                    width: tex.width,
                    height: tex.height,
                    colorkey_type: tex.colorkey_type as u32,
                    colorkey: tex.colorkey.to_color(),
                    file_name: tex.file_name.to_vec(),
                    data: tex.data,
                    tss_set: tex.tss_set,
                })
                .collect(),
        }
    }
}

impl CharMaterialTextureInfo {
    fn metadata_texture_file_name(
        metadata: Option<&PkoMaterialMetadata>,
        fallback_stem: &str,
    ) -> String {
        let metadata_name = metadata
            .and_then(|metadata| metadata.tex_seq.first())
            .map(|texture| text_encoding::decode_gbk_cstr(&texture.file_name))
            .filter(|name| !name.is_empty());

        metadata_name.unwrap_or_else(|| format!("{fallback_stem}.bmp"))
    }

    fn texture_file_name_cstr(file_name: &str) -> [u8; LW_MAX_NAME] {
        text_encoding::encode_gbk_cstr::<LW_MAX_NAME>(file_name)
    }

    pub(crate) fn pko_texture_source_extras(
        file_name: &str,
        raw_bytes: &[u8],
    ) -> Option<Box<RawValue>> {
        let extras = PkoTextureSourceExtras {
            pko_texture_source: PkoTextureSourceMetadata {
                file_name: file_name.to_string(),
                data_base64: BASE64_STANDARD.encode(raw_bytes),
            },
        };
        serde_json::to_string(&extras)
            .ok()
            .and_then(|json| RawValue::from_string(json).ok())
    }

    fn apply_gltf_material_colors(&mut self, gltf_mat: &gltf::Material<'_>) {
        let roughness = gltf_mat.pbr_metallic_roughness();
        let base_color_factor = roughness.base_color_factor();
        let emissive_factor = gltf_mat.emissive_factor();

        self.material = CharMaterial {
            emi: Some(ColorValue4F {
                r: emissive_factor[0],
                g: emissive_factor[1],
                b: emissive_factor[2],
                a: 0.0,
            }),
            dif: ColorValue4F {
                r: base_color_factor[0],
                g: base_color_factor[1],
                b: base_color_factor[2],
                a: base_color_factor[3],
            },
            amb: ColorValue4F {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
            spe: Some(ColorValue4F {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            }),
            power: 0.0,
        };
    }

    fn file_texture_info(file_name: &str) -> TextureInfo {
        TextureInfo {
            stage: 0,
            level: u32::MAX,
            usage: 0,
            d3d_format: D3DFormat::Unknown,
            d3d_pool: D3DPool::Managed,
            _type: TextureType::File,
            colorkey: LwColorValue4b::from_color(0),
            colorkey_type: ColorKeyType::None,
            data: 0,
            byte_alignment_flag: 0,
            file_name: Self::texture_file_name_cstr(file_name),
            width: 0,
            height: 0,
            tss_set: [RenderStateAtom::new(); 8],
        }
    }

    fn image_data_for_source<'a>(
        images: &'a [gltf::image::Data],
        source_image: &gltf::Image<'_>,
    ) -> anyhow::Result<&'a gltf::image::Data> {
        images.get(source_image.index()).ok_or_else(|| {
            anyhow::anyhow!(
                "glTF image {} is referenced by a material but decoded image data is missing",
                source_image.index()
            )
        })
    }

    fn texture_output_path(
        texture_output_dir: Option<&Path>,
        file_name: &str,
    ) -> std::path::PathBuf {
        let file_name = Path::new(file_name)
            .file_name()
            .and_then(|file_name| file_name.to_str())
            .filter(|file_name| !file_name.is_empty())
            .unwrap_or(file_name);

        texture_output_dir
            .map(Path::to_path_buf)
            .unwrap_or_else(|| std::path::PathBuf::from("./imports/character/texture/character"))
            .join(file_name)
    }

    pub(crate) fn pko_metadata_extras(&self) -> Option<Box<RawValue>> {
        let extras = PkoMaterialExtras {
            pko_material: PkoMaterialMetadata::from(self),
        };
        serde_json::to_string(&extras)
            .ok()
            .and_then(|json| RawValue::from_string(json).ok())
    }

    fn pko_metadata_from_gltf_material(
        material: &gltf::Material<'_>,
    ) -> Option<PkoMaterialMetadata> {
        material
            .extras()
            .as_ref()
            .and_then(|extras| serde_json::from_str::<PkoMaterialExtras>(extras.get()).ok())
            .map(|extras| extras.pko_material)
    }

    fn pko_texture_source_bytes_from_gltf_image(image: &gltf::Image<'_>) -> Option<Vec<u8>> {
        image
            .extras()
            .as_ref()
            .and_then(|extras| serde_json::from_str::<PkoTextureSourceExtras>(extras.get()).ok())
            .and_then(|extras| {
                BASE64_STANDARD
                    .decode(extras.pko_texture_source.data_base64)
                    .ok()
            })
    }

    fn write_gltf_texture_image(
        source_image: &gltf::Image<'_>,
        image_data: &gltf::image::Data,
        output_path: &Path,
    ) -> anyhow::Result<()> {
        if let Some(parent) = output_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        if let Some(raw_bytes) = Self::pko_texture_source_bytes_from_gltf_image(source_image) {
            std::fs::write(output_path, raw_bytes)?;
        } else {
            converter::convert_gltf_image_to_bmp(
                image_data,
                output_path,
                &TextureConvertOptions::default(),
            )?;
        }

        Ok(())
    }

    fn apply_pko_metadata(&mut self, metadata: Option<&PkoMaterialMetadata>) {
        let Some(metadata) = metadata else {
            return;
        };

        self.opacity = metadata.opacity;
        self.transp_type = MaterialTextureInfoTransparencyType::try_from(metadata.transp_type)
            .unwrap_or(self.transp_type);
        self.material = CharMaterial {
            dif: ColorValue4F::from_slice(&metadata.material.dif),
            amb: ColorValue4F::from_slice(&metadata.material.amb),
            spe: metadata.material.spe.as_ref().map(ColorValue4F::from_slice),
            emi: metadata.material.emi.as_ref().map(ColorValue4F::from_slice),
            power: metadata.material.power,
        };
        self.rs_set = metadata.rs_set;

        for (texture, texture_metadata) in self.tex_seq.iter_mut().zip(&metadata.tex_seq) {
            texture.stage = texture_metadata.stage;
            texture.level = texture_metadata.level;
            texture.usage = texture_metadata.usage;
            texture.d3d_format =
                D3DFormat::try_from(texture_metadata.d3d_format).unwrap_or(texture.d3d_format);
            texture.d3d_pool =
                D3DPool::try_from(texture_metadata.d3d_pool).unwrap_or(texture.d3d_pool);
            texture.byte_alignment_flag = texture_metadata.byte_alignment_flag;
            texture._type =
                TextureType::try_from(texture_metadata.texture_type).unwrap_or(texture._type);
            texture.width = texture_metadata.width;
            texture.height = texture_metadata.height;
            texture.colorkey_type = ColorKeyType::try_from(texture_metadata.colorkey_type)
                .unwrap_or(texture.colorkey_type);
            texture.colorkey = LwColorValue4b::from_color(texture_metadata.colorkey);
            texture.file_name = [0; LW_MAX_NAME];
            let file_name_len = texture_metadata.file_name.len().min(LW_MAX_NAME);
            texture.file_name[..file_name_len]
                .copy_from_slice(&texture_metadata.file_name[..file_name_len]);
            texture.data = texture_metadata.data;
            texture.tss_set = texture_metadata.tss_set;
        }
    }

    pub fn new() -> Self {
        let rs_set = [RenderStateAtom::new(); 8];
        let tex_seq = [
            TextureInfo::new(),
            TextureInfo::new(),
            TextureInfo::new(),
            TextureInfo::new(),
        ];
        Self {
            opacity: 1.0,
            transp_type: MaterialTextureInfoTransparencyType::Filter,
            material: CharMaterial::new(),
            rs_set,
            tex_seq,
        }
    }

    pub fn from_gltf(
        gltf: &Document,
        buffers: &Vec<buffer::Data>,
        images: &Vec<gltf::image::Data>,
        model_id: u32,
        texture_output_dir: Option<&Path>,
    ) -> anyhow::Result<Vec<Self>> {
        let mut material_seq: Vec<Self> = vec![];
        let mut material = Self::new();
        material.transp_type = MaterialTextureInfoTransparencyType::Filter;
        material.opacity = 1.0;

        let model_id = format!("{:0>10}", model_id * 1000000);

        for gltf_mat in gltf.materials() {
            let pko_metadata = Self::pko_metadata_from_gltf_material(&gltf_mat);
            let roughness = gltf_mat.pbr_metallic_roughness();
            material.apply_gltf_material_colors(&gltf_mat);
            if let Some(base_color_texture) = roughness.base_color_texture() {
                let texture = base_color_texture.texture();
                let source_image = texture.source();
                let image_data = Self::image_data_for_source(images, &source_image)?;
                let texture_file_name =
                    Self::metadata_texture_file_name(pko_metadata.as_ref(), &model_id);
                let output_path = Self::texture_output_path(texture_output_dir, &texture_file_name);
                Self::write_gltf_texture_image(&source_image, image_data, &output_path)?;

                material.tex_seq[0] = Self::file_texture_info(&texture_file_name);
            }
            material.apply_pko_metadata(pko_metadata.as_ref());
        }

        material_seq.push(material);
        Ok(material_seq)
    }

    /// Import material for a specific primitive from a glTF document
    /// This is used for multi-part models where each primitive may have its own material
    pub fn from_gltf_primitive(
        gltf: &Document,
        _buffers: &Vec<buffer::Data>,
        images: &Vec<gltf::image::Data>,
        model_id: u32,
        primitive_index: usize,
        texture_output_dir: Option<&Path>,
    ) -> anyhow::Result<Vec<Self>> {
        let mut material_seq: Vec<Self> = vec![];
        let mut material = Self::new();
        material.transp_type = MaterialTextureInfoTransparencyType::Filter;
        material.opacity = 1.0;

        // Find the specific primitive and get its material
        let mut current_idx = 0;
        let mut found_material = None;

        for mesh in gltf.meshes() {
            for primitive in mesh.primitives() {
                if current_idx == primitive_index {
                    found_material = Some(primitive.material());
                    break;
                }
                current_idx += 1;
            }
            if found_material.is_some() {
                break;
            }
        }

        // Generate file name based on model_id and primitive_index
        // e.g., model 725, primitive 1 -> 0725000001.bmp
        let file_id = format!("{:0>10}", model_id * 1000000 + primitive_index as u32);
        let pko_metadata = found_material
            .as_ref()
            .and_then(Self::pko_metadata_from_gltf_material);

        if let Some(gltf_mat) = found_material {
            let roughness = gltf_mat.pbr_metallic_roughness();
            material.apply_gltf_material_colors(&gltf_mat);

            if let Some(base_color_texture) = roughness.base_color_texture() {
                let texture = base_color_texture.texture();
                let source_image = texture.source();
                let image_data = Self::image_data_for_source(images, &source_image)?;
                let texture_file_name =
                    Self::metadata_texture_file_name(pko_metadata.as_ref(), &file_id);
                let output_path = Self::texture_output_path(texture_output_dir, &texture_file_name);
                Self::write_gltf_texture_image(&source_image, image_data, &output_path)?;

                material.tex_seq[0] = Self::file_texture_info(&texture_file_name);
            }
        }

        material.apply_pko_metadata(pko_metadata.as_ref());
        material_seq.push(material);
        Ok(material_seq)
    }

    /// Import material for a specific mesh from a glTF document
    /// This is the preferred method - each mesh becomes a separate LGO file
    /// Each mesh is expected to have exactly one primitive (idiomatic glTF structure)
    pub fn from_gltf_mesh(
        gltf: &Document,
        _buffers: &Vec<buffer::Data>,
        images: &Vec<gltf::image::Data>,
        model_id: u32,
        mesh_index: usize,
        texture_output_dir: Option<&Path>,
    ) -> anyhow::Result<Vec<Self>> {
        let mut material_seq: Vec<Self> = vec![];
        let mut material = Self::new();
        material.transp_type = MaterialTextureInfoTransparencyType::Filter;
        material.opacity = 1.0;

        // Get the mesh and its first primitive's material
        let gltf_mesh = gltf.meshes().nth(mesh_index).ok_or_else(|| {
            anyhow::anyhow!("Mesh index {} not found in glTF document", mesh_index)
        })?;

        let found_material = gltf_mesh.primitives().next().map(|p| p.material());

        // Generate file name based on model_id and mesh_index
        // e.g., model 725, mesh 1 -> 0725000001.bmp
        let file_id = format!("{:0>10}", model_id * 1000000 + mesh_index as u32);
        let pko_metadata = found_material
            .as_ref()
            .and_then(Self::pko_metadata_from_gltf_material);

        if let Some(gltf_mat) = found_material {
            let roughness = gltf_mat.pbr_metallic_roughness();
            material.apply_gltf_material_colors(&gltf_mat);

            if let Some(base_color_texture) = roughness.base_color_texture() {
                let texture = base_color_texture.texture();
                let source_image = texture.source();
                let image_data = Self::image_data_for_source(images, &source_image)?;
                let texture_file_name =
                    Self::metadata_texture_file_name(pko_metadata.as_ref(), &file_id);
                let output_path = Self::texture_output_path(texture_output_dir, &texture_file_name);
                Self::write_gltf_texture_image(&source_image, image_data, &output_path)?;

                material.tex_seq[0] = Self::file_texture_info(&texture_file_name);
            }
        }

        material.apply_pko_metadata(pko_metadata.as_ref());
        material_seq.push(material);
        Ok(material_seq)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use binrw::BinWrite;
    use std::io::Cursor;

    fn gltf_doc(json: &str) -> gltf::Document {
        let root = gltf::json::deserialize::from_str(json).expect("deserialize glTF JSON");
        gltf::Document::from_json(root).expect("create glTF document")
    }

    fn material_metadata_with_texture_name(file_name: &[u8]) -> PkoMaterialMetadata {
        let mut texture_name = vec![0; LW_MAX_NAME];
        texture_name[..file_name.len()].copy_from_slice(file_name);

        PkoMaterialMetadata {
            opacity: 1.0,
            transp_type: MaterialTextureInfoTransparencyType::Filter as u32,
            material: PkoCharMaterialMetadata {
                dif: [1.0, 1.0, 1.0, 1.0],
                amb: [1.0, 1.0, 1.0, 1.0],
                spe: None,
                emi: None,
                power: 0.0,
            },
            rs_set: [RenderStateAtom::new(); 8],
            tex_seq: vec![PkoTextureInfoMetadata {
                stage: 0,
                level: 0,
                usage: 0,
                d3d_format: D3DFormat::Unknown as u32,
                d3d_pool: D3DPool::Managed as u32,
                byte_alignment_flag: 0,
                texture_type: TextureType::File as u32,
                width: 0,
                height: 0,
                colorkey_type: ColorKeyType::None as u32,
                colorkey: 0,
                file_name: texture_name,
                data: 0,
                tss_set: [RenderStateAtom::new(); 8],
            }],
        }
    }

    #[test]
    fn char_material_texture_info_binary_size_matches_serialized_payload() {
        let mut material = CharMaterialTextureInfo::new();
        material.opacity = 0.5;
        material.transp_type = MaterialTextureInfoTransparencyType::Additive1;
        material.material.power = 12.0;
        material.tex_seq[0] = CharMaterialTextureInfo::file_texture_info("texture.bmp");

        let mut cursor = Cursor::new(Vec::new());
        material
            .write_le(&mut cursor)
            .expect("serialize material texture info");

        assert_eq!(material.binary_size(), cursor.into_inner().len());
    }

    #[test]
    fn metadata_texture_file_name_decodes_gbk_texture_names() {
        let metadata =
            material_metadata_with_texture_name(&[0xb2, 0xe2, 0xca, 0xd4, b'.', b'b', b'm', b'p']);

        assert_eq!(
            CharMaterialTextureInfo::metadata_texture_file_name(Some(&metadata), "fallback"),
            "测试.bmp"
        );
    }

    #[test]
    fn texture_file_name_cstr_encodes_gbk_texture_names() {
        let bytes = CharMaterialTextureInfo::texture_file_name_cstr("测试.bmp");

        assert_eq!(
            &bytes[..8],
            &[0xb2, 0xe2, 0xca, 0xd4, b'.', b'b', b'm', b'p']
        );
        assert_eq!(bytes[8], 0);
    }

    #[test]
    fn texture_source_extras_roundtrip_original_bytes() {
        let extras =
            CharMaterialTextureInfo::pko_texture_source_extras("source.bmp", b"original bmp bytes")
                .expect("texture source extras");
        let json = format!(
            r#"{{
                "asset": {{"version": "2.0"}},
                "images": [
                    {{
                        "uri": "data:image/png;base64,AA==",
                        "extras": {}
                    }}
                ]
            }}"#,
            extras.get()
        );
        let doc = gltf_doc(&json);
        let image = doc.images().next().expect("image");

        assert_eq!(
            CharMaterialTextureInfo::pko_texture_source_bytes_from_gltf_image(&image)
                .expect("source texture bytes"),
            b"original bmp bytes"
        );
    }

    #[test]
    fn untextured_gltf_mesh_material_does_not_reference_missing_texture() {
        let doc = gltf_doc(
            r#"{
                "asset": { "version": "2.0" },
                "buffers": [{ "byteLength": 0 }],
                "bufferViews": [{ "buffer": 0, "byteLength": 0 }],
                "accessors": [{
                    "bufferView": 0,
                    "componentType": 5126,
                    "count": 0,
                    "type": "VEC3",
                    "min": [0.0, 0.0, 0.0],
                    "max": [0.0, 0.0, 0.0]
                }],
                "materials": [{
                    "pbrMetallicRoughness": {
                        "baseColorFactor": [0.25, 0.5, 0.75, 1.0]
                    }
                }],
                "meshes": [{
                    "primitives": [{
                        "attributes": { "POSITION": 0 },
                        "material": 0
                    }]
                }]
            }"#,
        );

        let materials =
            CharMaterialTextureInfo::from_gltf_mesh(&doc, &Vec::new(), &Vec::new(), 3001, 0, None)
                .expect("import untextured material");

        let texture = &materials[0].tex_seq[0];
        assert_eq!(texture._type, TextureType::InvalidMax);
        assert!(texture.file_name.iter().all(|byte| *byte == 0));
        assert_eq!(materials[0].material.dif.r, 0.25);
        assert_eq!(materials[0].material.dif.g, 0.5);
        assert_eq!(materials[0].material.dif.b, 0.75);
        assert_eq!(materials[0].material.dif.a, 1.0);
    }

    #[test]
    fn textured_gltf_material_reports_missing_decoded_image_data() {
        let doc = gltf_doc(
            r#"{
                "asset": { "version": "2.0" },
                "buffers": [{ "byteLength": 0 }],
                "bufferViews": [{ "buffer": 0, "byteLength": 0 }],
                "accessors": [{
                    "bufferView": 0,
                    "componentType": 5126,
                    "count": 0,
                    "type": "VEC3",
                    "min": [0.0, 0.0, 0.0],
                    "max": [0.0, 0.0, 0.0]
                }],
                "images": [{ "uri": "missing.png" }],
                "textures": [{ "source": 0 }],
                "materials": [{
                    "pbrMetallicRoughness": {
                        "baseColorTexture": { "index": 0 }
                    }
                }],
                "meshes": [{
                    "primitives": [{
                        "attributes": { "POSITION": 0 },
                        "material": 0
                    }]
                }]
            }"#,
        );

        let error = match CharMaterialTextureInfo::from_gltf_mesh(
            &doc,
            &Vec::new(),
            &Vec::new(),
            3001,
            0,
            None,
        ) {
            Ok(_) => panic!("textured material with missing decoded image data should fail"),
            Err(error) => error.to_string(),
        };

        assert!(error.contains("decoded image data is missing"));
    }
}

impl BinWrite for CharMaterialTextureInfo {
    type Args<'a> = ();

    fn write_options<W: std::io::Write + Seek>(
        &self,
        writer: &mut W,
        endian: binrw::Endian,
        args: Self::Args<'_>,
    ) -> binrw::BinResult<()> {
        f32::write_le(&self.opacity, writer)?;
        MaterialTextureInfoTransparencyType::write_le(&self.transp_type, writer)?;
        CharMaterial::write_le(&self.material, writer)?;
        for rs in self.rs_set.iter() {
            RenderStateAtom::write_le(rs, writer)?;
        }

        for tex in self.tex_seq.iter() {
            TextureInfo::write_le(tex, writer)?;
        }

        Ok(())
    }
}
