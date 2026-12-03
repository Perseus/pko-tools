use std::{
    path::{Path, PathBuf},
    vec,
};

use crate::{
    animation::character::LW_INVALID_INDEX,
    character::{
        helper::{
            BoundingBoxInfo, BoundingSphereInfo, HelperBoxInfo, HelperDummyInfo,
            HelperMeshFaceInfo, HelperMeshInfo, HELPER_TYPE_BBOX, HELPER_TYPE_BOX,
            HELPER_TYPE_BSPHERE, HELPER_TYPE_DUMMY, HELPER_TYPE_MESH,
        },
        texture,
    },
    d3d::D3DRenderStateType,
    map::lmo_types::{LmoAnimData, LmoBoneAnimData, LmoMtlOpacAnim, LmoTexImgAnim, LmoTexUvAnim},
    math::{coord_transform::CoordTransform, LwBox, LwMatrix44, LwPlane, LwSphere, LwVector3},
};
use binrw::{binwrite, BinWrite};
use cgmath::{Matrix4, SquareMatrix, Vector3};
use gltf::{buffer, image, json as gltf_json, Document};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use super::{
    helper::HelperData, mesh::CharacterMeshInfo, texture::CharMaterialTextureInfo,
    GLTFFieldsToAggregate,
};

pub const EXP_OBJ_VERSION_0_0_0_0: u32 = 0x00000000;
pub const EXP_OBJ_VERSION_1_0_0_0: u32 = 0x00001000;
pub const EXP_OBJ_VERSION_1_0_0_1: u32 = 0x00001001;
pub const EXP_OBJ_VERSION_1_0_0_2: u32 = 0x00001002;
pub const EXP_OBJ_VERSION_1_0_0_3: u32 = 0x00001003;
pub const EXP_OBJ_VERSION_1_0_0_4: u32 = 0x00001004;
pub const EXP_OBJ_VERSION_1_0_0_5: u32 = 0x00001005;
pub const EXP_OBJ_VERSION: u32 = EXP_OBJ_VERSION_1_0_0_5;

pub const MTLTEX_VERSION0000: u32 = 0x00000000;
pub const MTLTEX_VERSION0001: u32 = 0x00000001;
pub const MTLTEX_VERSION0002: u32 = 0x00000002;
pub const MTLTEX_VERSION: u32 = MTLTEX_VERSION0002;

pub const MESH_VERSION0000: u32 = 0x00000000;
pub const MESH_VERSION0001: u32 = 0x00000001;
pub const MESH_VERSION: u32 = MESH_VERSION0001;

pub const LW_MAX_TEXTURESTAGE_NUM: u32 = 4;
pub const LW_MTL_RS_NUM: u32 = 8;

pub const D3DRS_ALPHAFUNC: u32 = D3DRenderStateType::AlphaFunc as u32;
pub const D3DRS_ALPHAREF: u32 = D3DRenderStateType::AlphaRef as u32;

pub const LW_RENDERCTRL_VS_FIXEDFUNCTION: u32 = 1;
pub const LW_RENDERCTRL_VS_VERTEXBLEND: u32 = 2;
pub const LW_RENDERCTRL_VS_VERTEXBLEND_DX9: u32 = 3;
pub const LW_RENDERCTRL_VS_USER: u32 = 0x100;
pub const LW_RENDERCTRL_VS_INVALID: u32 = 0xffffffff;

#[repr(u32)]
#[derive(Debug, Default, Copy, Clone, Serialize)]
#[binwrite]
#[bw(repr = u32)]
pub enum GeomObjType {
    #[default]
    Generic = 0,

    BB = 1,
    BB2 = 2,
}

#[derive(Debug, Default, Copy, Clone, Serialize, BinWrite)]
pub struct RenderStateValue {
    pub state: u32,
    pub value: u32,
}

/// Matches lwRenderStateSetTemplate in the client source.
/// SET_SIZE and SEQUENCE_SIZE are compile-time constants in C++ (not stored in the binary).
#[derive(Debug, Clone, BinWrite)]
pub struct RenderStateSetTemplate<const SET_SIZE: usize, const SEQ_SIZE: usize> {
    pub rsv_seq: [[RenderStateValue; SEQ_SIZE]; SET_SIZE],
}

impl<const SET_SIZE: usize, const SEQ_SIZE: usize> Serialize
    for RenderStateSetTemplate<SET_SIZE, SEQ_SIZE>
{
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut s = serializer.serialize_struct("RenderStateSetTemplate", 1)?;
        let rows: Vec<&[RenderStateValue]> = self.rsv_seq.iter().map(|r| r.as_slice()).collect();
        s.serialize_field("rsv_seq", &rows)?;
        s.end()
    }
}

impl<const SET_SIZE: usize, const SEQ_SIZE: usize> RenderStateSetTemplate<SET_SIZE, SEQ_SIZE> {
    pub fn new() -> Self {
        let rsv_seq = [[RenderStateValue::default(); SEQ_SIZE]; SET_SIZE];
        Self { rsv_seq }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, BinWrite)]
pub struct RenderCtrlCreateInfo {
    // this determines the type of rendering pipeline or vertex shader behaviour that the object will use
    // FILE: lwPrimitive.cpp, FN: ExtractGeomObjInfo
    // VALUES FILE: lwlTypes.h, lwRenderCtrlVSTypeEnum
    // valid values:
    // RENDERCTRL_VS_FIXEDFUNCTION = 1
    // RENDERCTRL_VS_VERTEXBLEND = 2
    // RENDERCTRL_VS_VERTEXBLEND_DX9 = 3
    // RENDERCTRL_VS_USER = 0x100 (from 256 - 512)
    // RENDERCTRL_VS_INVALID = 0xffffffff
    pub ctrl_id: u32,

    // vertex declaration ID. FILE: lwPrimitive.cpp, FN: ExtractGeomObjInfo
    // vertex declarations are the format of a vertex in memory
    // vertexes are the points that make up a mesh
    // they can carry a lot more data apart from just the position like
    // normals, texture coordinates, color, bone weights etc.
    // the declaration defines the layout of this data
    // so that when that vertex is passed to a vertex shader
    // the shader knows how to interpret it
    // simple eg. if you have a vertex with position, normal and texture coordinates
    // the declaration would be something like "position, normal, texcoord"
    // and the shader would know that the first 12 bytes are the position
    // the next 12 bytes are the normal and the last 8 bytes are the texcoord
    pub decl_id: u32,

    // vertex shader ID. TODO: understand how this is used in the rendering process. FILE: lwPrimitive.cpp, FN: ExtractGeomObjInfo
    pub vs_id: u32,

    // does not seem to be used for anything, it is set to INVALID_INDEX. FILE: lwlTypes.h, FN: lwRenderCtrlCreateInfo_Construct
    pub ps_id: u32,
}

#[derive(Serialize, Deserialize, Clone, BinWrite)]
pub struct StateCtrl {
    // 8 flags that determine the state of an object in the scene/game world
    // possible values -
    // FLAG           -          POSITION    -     VALUE   -     Use
    // STATE_VISIBLE           - 0           -     0/1     -     Used to determine if the object is visible or not
    // STATE_ENABLE            - 1           -     0/1     -     Used to determine if the object is enabled for updates and interactions
    // STATE_UPDATETRANSPSTATE - 3           -     0/1     -     Used to determine if the object's transparency state should be updated. Check _UpdateTransparentState in lwNodeObject.cpp
    // STATE_TRANSPARENT       - 4           -     0/1     -     Used to determine if the object is transparent or not
    // STATE_FRAMECULLING      - 5           -     0/1     -     Used to determine if an object should be culled (not rendered) if it is outside the player's camera view
    // STATE_INVALID           - 6           -     0/1     -     Invalid/uninitialized state
    pub _state_seq: [u8; 8],
}

#[derive(Serialize, BinWrite)]
pub struct CharGeoModelInfoHeader {
    pub id: u32,
    pub parent_id: u32,
    pub _type: u32,
    pub mat_local: LwMatrix44,
    pub rcci: RenderCtrlCreateInfo,
    pub state_ctrl: StateCtrl,

    // total memory size occupied by the material textures (mtl_sql) associated with the object
    // a material is a set of properties that determine how an object is rendered
    // it can include things like color, texture, transparency, shininess etc.
    // the material textures are the textures that are used to define these properties
    // eg. a texture for the color, a texture for the normal map, a texture for the specular map etc.
    // the material textures are stored in a separate file and are loaded into memory when the object is loaded
    // FILE: lwExpObj.cpp, struct: LwGeomObjInfo
    pub mtl_size: u32,

    // total memory of the geometric mesh data associated with the object
    // it would include things like vertex data (positions, normals, uvs), index data (how the vertices are connected to form triangles), bone weights etc.
    // calculation done by a->Mesh_size = lwMeshInfo_GetDataSize(&a->mesh) - FILE: lwExpObj.cpp, FN: lwMeshInfo_GetDataSize
    // FILE: lwExpObj.cpp, struct: LwGeomObjInfo
    pub mesh_size: u32,

    // total memory of helper data like dummy_seq, box_seq, mesh_seq, bbox_seq, bsphere_seq
    // struct of helper data can be found in lwExpObj.h, struct: lwHelperInfo
    pub helper_size: u32,

    // total memory of animation data (bones, keyframes, matrices etc.)
    pub anim_size: u32,
}

// the LGO model structure
// FILE: lwExpObj.cpp, FN: lwGeomObjInfo::Load
#[derive(Serialize)]
#[binwrite]
pub struct CharacterGeometricModel {
    pub version: u32,
    pub header: CharGeoModelInfoHeader,

    #[bw(if(*version == EXP_OBJ_VERSION_0_0_0_0))]
    pub old_version: u32,

    pub material_num: u32,

    pub material_seq: Option<Vec<CharMaterialTextureInfo>>,

    pub mesh_info: Option<CharacterMeshInfo>,

    pub helper_data: Option<HelperData>,

    // Embedded animation data (parsed from anim_section when anim_size > 0)
    #[bw(ignore)]
    pub animation: Option<LmoAnimData>,
    #[bw(ignore)]
    pub bone_animation: Option<LmoBoneAnimData>,
    #[bw(ignore)]
    pub texuv_anims: Vec<LmoTexUvAnim>,
    #[bw(ignore)]
    pub teximg_anims: Vec<LmoTexImgAnim>,
    #[bw(ignore)]
    pub mtlopac_anims: Vec<LmoMtlOpacAnim>,
}

#[derive(Clone, Serialize, Deserialize)]
struct PkoModelMeshExtras {
    pko_model: PkoModelMetadata,
}

const PKO_COORDINATE_SPACE_GLTF_Y_UP: &str = "gltf_y_up_from_pko_lh_z_up";

#[derive(Clone, Serialize, Deserialize)]
struct PkoModelMetadata {
    version: u32,
    old_version: u32,
    material_num: u32,
    header: PkoModelHeaderMetadata,
}

#[derive(Clone, Serialize, Deserialize)]
struct PkoModelHeaderMetadata {
    id: u32,
    parent_id: u32,
    obj_type: u32,
    mat_local: [f32; 16],
    rcci: RenderCtrlCreateInfo,
    state_ctrl: StateCtrl,
    mtl_size: u32,
    mesh_size: u32,
    helper_size: u32,
    anim_size: u32,
}

#[derive(Clone, Deserialize)]
struct PkoHelperMeshFaceExtras {
    vertex: [u32; 3],
    adj_face: [u32; 3],
    plane: [f32; 4],
    center: [f32; 3],
}

impl From<&CharacterGeometricModel> for PkoModelMetadata {
    fn from(model: &CharacterGeometricModel) -> Self {
        Self {
            version: model.version,
            old_version: model.old_version,
            material_num: model.material_num,
            header: PkoModelHeaderMetadata {
                id: model.header.id,
                parent_id: model.header.parent_id,
                obj_type: model.header._type,
                mat_local: model.header.mat_local.to_slice(),
                rcci: model.header.rcci.clone(),
                state_ctrl: model.header.state_ctrl.clone(),
                mtl_size: model.header.mtl_size,
                mesh_size: model.header.mesh_size,
                helper_size: model.header.helper_size,
                anim_size: model.header.anim_size,
            },
        }
    }
}

impl CharacterGeometricModel {
    fn document_needs_pko_coordinate_restore(gltf: &Document) -> bool {
        let Some(skin) = gltf.skins().next() else {
            return false;
        };
        let Some(extras) = skin.extras() else {
            return true;
        };
        let parsed: serde_json::Value =
            serde_json::from_str(extras.get()).unwrap_or_else(|_| serde_json::json!({}));
        parsed
            .get("pko_coordinate_space")
            .and_then(|value| value.as_str())
            == Some(PKO_COORDINATE_SPACE_GLTF_Y_UP)
    }

    fn restore_position_from_gltf(value: [f32; 3], ct: Option<&CoordTransform>) -> [f32; 3] {
        ct.map(|ct| ct.extras_position(value)).unwrap_or(value)
    }

    fn restore_matrix44_from_gltf(value: LwMatrix44, ct: Option<&CoordTransform>) -> LwMatrix44 {
        if let Some(ct) = ct {
            LwMatrix44::from_slice(&ct.matrix4_col_major(value.to_slice()))
        } else {
            value
        }
    }

    fn fixed_name_from_bytes(name_bytes: Option<Vec<u8>>) -> [u8; 32] {
        let mut name = [0u8; 32];
        if let Some(name_bytes) = name_bytes {
            let len = name_bytes.len().min(name.len());
            name[..len].copy_from_slice(&name_bytes[..len]);
        }
        name
    }

    fn helper_mesh_from_extras(
        id: u32,
        mesh_type: u32,
        sub_type: u32,
        state: u32,
        name_bytes: Option<Vec<u8>>,
        box_center: [f32; 3],
        box_extents: [f32; 3],
        vertices: Vec<[f32; 3]>,
        faces: Vec<PkoHelperMeshFaceExtras>,
        mat: LwMatrix44,
        coordinate_restore: Option<&CoordTransform>,
    ) -> HelperMeshInfo {
        let box_center = Self::restore_position_from_gltf(box_center, coordinate_restore);
        let box_extents = Self::restore_position_from_gltf(box_extents, coordinate_restore);
        let vertex_seq: Vec<LwVector3> = vertices
            .into_iter()
            .map(|vertex| Self::restore_position_from_gltf(vertex, coordinate_restore))
            .map(|vertex| LwVector3(Vector3::new(vertex[0], vertex[1], vertex[2])))
            .collect();
        let face_seq: Vec<HelperMeshFaceInfo> = faces
            .into_iter()
            .map(|face| {
                let center = Self::restore_position_from_gltf(face.center, coordinate_restore);
                let normal = Self::restore_position_from_gltf(
                    [face.plane[0], face.plane[1], face.plane[2]],
                    coordinate_restore,
                );
                HelperMeshFaceInfo {
                    vertex: face.vertex,
                    adj_face: face.adj_face,
                    plane: LwPlane {
                        a: normal[0],
                        b: normal[1],
                        c: normal[2],
                        d: face.plane[3],
                    },
                    center: LwVector3(Vector3::new(center[0], center[1], center[2])),
                }
            })
            .collect();

        HelperMeshInfo {
            id,
            _type: mesh_type,
            sub_type,
            name: Self::fixed_name_from_bytes(name_bytes),
            state,
            mat,
            _box: LwBox {
                c: LwVector3(Vector3::new(box_center[0], box_center[1], box_center[2])),
                r: LwVector3(Vector3::new(box_extents[0], box_extents[1], box_extents[2])),
            },
            vertex_num: vertex_seq.len() as u32,
            face_num: face_seq.len() as u32,
            vertex_seq,
            face_seq,
        }
    }

    pub fn pko_metadata_extras(&self) -> Option<Box<RawValue>> {
        let extras = PkoModelMeshExtras {
            pko_model: PkoModelMetadata::from(self),
        };
        serde_json::to_string(&extras)
            .ok()
            .and_then(|json| RawValue::from_string(json).ok())
    }

    fn pko_metadata_from_mesh(mesh: &::gltf::Mesh<'_>) -> Option<PkoModelMetadata> {
        mesh.extras()
            .as_ref()
            .and_then(|extras| serde_json::from_str::<PkoModelMeshExtras>(extras.get()).ok())
            .map(|extras| extras.pko_model)
    }

    fn pko_metadata_from_first_mesh(gltf: &Document) -> Option<PkoModelMetadata> {
        gltf.meshes()
            .next()
            .and_then(|mesh| Self::pko_metadata_from_mesh(&mesh))
    }

    fn pko_metadata_from_primitive_index(
        gltf: &Document,
        primitive_index: usize,
    ) -> Option<PkoModelMetadata> {
        let mut current_idx = 0;
        for mesh in gltf.meshes() {
            for _primitive in mesh.primitives() {
                if current_idx == primitive_index {
                    return Self::pko_metadata_from_mesh(&mesh);
                }
                current_idx += 1;
            }
        }
        None
    }

    fn pko_metadata_from_mesh_index(
        gltf: &Document,
        mesh_index: usize,
    ) -> Option<PkoModelMetadata> {
        gltf.meshes()
            .nth(mesh_index)
            .and_then(|mesh| Self::pko_metadata_from_mesh(&mesh))
    }

    fn mesh_index_for_primitive_index(gltf: &Document, primitive_index: usize) -> Option<usize> {
        let mut current_idx = 0;
        for mesh in gltf.meshes() {
            let primitive_count = mesh.primitives().count();
            if primitive_index < current_idx + primitive_count {
                return Some(mesh.index());
            }
            current_idx += primitive_count;
        }
        None
    }

    fn apply_pko_metadata(&mut self, metadata: Option<&PkoModelMetadata>) {
        let Some(metadata) = metadata else {
            return;
        };

        self.version = metadata.version;
        self.old_version = metadata.old_version;
        self.material_num = metadata.material_num;
        self.header.id = metadata.header.id;
        self.header.parent_id = metadata.header.parent_id;
        self.header._type = metadata.header.obj_type;
        self.header.mat_local = LwMatrix44::from_slice(&metadata.header.mat_local);
        self.header.rcci = metadata.header.rcci.clone();
        self.header.state_ctrl = metadata.header.state_ctrl.clone();
        self.header.mtl_size = metadata.header.mtl_size;
        self.header.mesh_size = metadata.header.mesh_size;
        self.header.helper_size = metadata.header.helper_size;
        self.header.anim_size = metadata.header.anim_size;

        if self.header.mtl_size == 0 {
            self.material_seq = None;
        }
        if self.header.mesh_size == 0 {
            self.mesh_info = None;
        }
        if self.header.helper_size == 0 {
            self.helper_data = None;
        }
    }

    pub fn get_gltf_mesh_primitive(
        &self,
        project_dir: &Path,
        fields_to_aggregate: &mut GLTFFieldsToAggregate,
        ct: Option<&CoordTransform>,
    ) -> anyhow::Result<gltf_json::mesh::Primitive> {
        let mesh_info = self.mesh_info.as_ref().unwrap();
        let primitive =
            mesh_info.get_gltf_primitive(project_dir, fields_to_aggregate, &self.material_seq, ct);

        Ok(primitive)
    }

    /// Get glTF helper nodes (dummy points, bounding spheres, etc.)
    /// The mesh_index parameter associates these helpers with a specific mesh for round-trip support
    pub fn get_gltf_helper_nodes_for_mesh(
        &self,
        mesh_index: usize,
        ct: Option<&CoordTransform>,
    ) -> Vec<gltf_json::Node> {
        if self.helper_data.is_none() {
            return vec![];
        }

        let helper_data = self.helper_data.as_ref().unwrap();
        let mut nodes = vec![];

        // Dummy points (attachment points for effects, items, etc.)
        for dummy in helper_data.dummy_seq.iter() {
            let mat = if let Some(ct) = ct {
                ct.matrix4_col_major(dummy.mat.to_slice())
            } else {
                dummy.mat.to_slice()
            };
            let mat_local = if let Some(ct) = ct {
                ct.matrix4_col_major(dummy.mat_local.to_slice())
            } else {
                dummy.mat_local.to_slice()
            };
            let mat_local_json = serde_json::to_string(&mat_local).unwrap_or_default();
            let node = gltf_json::Node {
                camera: None,
                children: None,
                extensions: None,
                matrix: Some(mat),
                mesh: None,
                name: Some(format!("Dummy{}", dummy.id)),
                rotation: None,
                scale: None,
                skin: None,
                translation: None,
                weights: None,
                extras: Some(
                    RawValue::from_string(format!(
                        r#"{{"type":"dummy","id":{},"parent_type":{},"parent_id":{},"mesh_index":{},"mat_local":{}}}"#,
                        dummy.id, dummy.parent_type, dummy.parent_id, mesh_index, mat_local_json
                    ))
                    .unwrap(),
                ),
            };
            nodes.push(node);
        }

        // Helper boxes
        for helper_box in helper_data.box_seq.iter() {
            let mat = if let Some(ct) = ct {
                ct.matrix4_col_major(helper_box.mat.to_slice())
            } else {
                helper_box.mat.to_slice()
            };
            let center = [
                helper_box._box.c.0.x,
                helper_box._box.c.0.y,
                helper_box._box.c.0.z,
            ];
            let extents = [
                helper_box._box.r.0.x,
                helper_box._box.r.0.y,
                helper_box._box.r.0.z,
            ];
            let center = if let Some(ct) = ct {
                ct.extras_position(center)
            } else {
                center
            };
            let extents = if let Some(ct) = ct {
                ct.scale(extents)
            } else {
                extents
            };
            let name_bytes_json = serde_json::to_string(&helper_box.name).unwrap_or_default();
            let node = gltf_json::Node {
                camera: None,
                children: None,
                extensions: None,
                matrix: Some(mat),
                mesh: None,
                name: Some(format!("Box{}", helper_box.id)),
                rotation: None,
                scale: None,
                skin: None,
                translation: None,
                weights: None,
                extras: Some(
                    RawValue::from_string(format!(
                        r#"{{"type":"box","id":{},"box_type":{},"state":{},"mesh_index":{},"center":[{},{},{}],"extents":[{},{},{}],"name_bytes":{}}}"#,
                        helper_box.id,
                        helper_box._type,
                        helper_box.state,
                        mesh_index,
                        center[0],
                        center[1],
                        center[2],
                        extents[0],
                        extents[1],
                        extents[2],
                        name_bytes_json
                    ))
                    .unwrap(),
                ),
            };
            nodes.push(node);
        }

        // Helper meshes
        for helper_mesh in helper_data.mesh_seq.iter() {
            let mat = if let Some(ct) = ct {
                ct.matrix4_col_major(helper_mesh.mat.to_slice())
            } else {
                helper_mesh.mat.to_slice()
            };
            let box_center = [
                helper_mesh._box.c.0.x,
                helper_mesh._box.c.0.y,
                helper_mesh._box.c.0.z,
            ];
            let box_extents = [
                helper_mesh._box.r.0.x,
                helper_mesh._box.r.0.y,
                helper_mesh._box.r.0.z,
            ];
            let box_center = if let Some(ct) = ct {
                ct.extras_position(box_center)
            } else {
                box_center
            };
            let box_extents = if let Some(ct) = ct {
                ct.scale(box_extents)
            } else {
                box_extents
            };
            let vertices: Vec<[f32; 3]> = helper_mesh
                .vertex_seq
                .iter()
                .map(|vertex| [vertex.0.x, vertex.0.y, vertex.0.z])
                .map(|vertex| {
                    if let Some(ct) = ct {
                        ct.extras_position(vertex)
                    } else {
                        vertex
                    }
                })
                .collect();
            let faces: Vec<serde_json::Value> = helper_mesh
                .face_seq
                .iter()
                .map(|face| {
                    let center = [face.center.0.x, face.center.0.y, face.center.0.z];
                    let center = if let Some(ct) = ct {
                        ct.extras_position(center)
                    } else {
                        center
                    };
                    let normal = [face.plane.a, face.plane.b, face.plane.c];
                    let normal = if let Some(ct) = ct {
                        ct.extras_position(normal)
                    } else {
                        normal
                    };
                    serde_json::json!({
                        "vertex": face.vertex,
                        "adj_face": face.adj_face,
                        "plane": [normal[0], normal[1], normal[2], face.plane.d],
                        "center": center
                    })
                })
                .collect();
            let name_bytes_json = serde_json::to_string(&helper_mesh.name).unwrap_or_default();
            let vertices_json = serde_json::to_string(&vertices).unwrap_or_default();
            let faces_json = serde_json::to_string(&faces).unwrap_or_default();
            let node = gltf_json::Node {
                camera: None,
                children: None,
                extensions: None,
                matrix: Some(mat),
                mesh: None,
                name: Some(format!("HelperMesh{}", helper_mesh.id)),
                rotation: None,
                scale: None,
                skin: None,
                translation: None,
                weights: None,
                extras: Some(
                    RawValue::from_string(format!(
                        r#"{{"type":"mesh","id":{},"mesh_type":{},"sub_type":{},"state":{},"mesh_index":{},"name_bytes":{},"box_center":[{},{},{}],"box_extents":[{},{},{}],"vertices":{},"faces":{}}}"#,
                        helper_mesh.id,
                        helper_mesh._type,
                        helper_mesh.sub_type,
                        helper_mesh.state,
                        mesh_index,
                        name_bytes_json,
                        box_center[0],
                        box_center[1],
                        box_center[2],
                        box_extents[0],
                        box_extents[1],
                        box_extents[2],
                        vertices_json,
                        faces_json
                    ))
                    .unwrap(),
                ),
            };
            nodes.push(node);
        }

        // Bounding spheres
        for bsphere in helper_data.bsphere_seq.iter() {
            let mat = if let Some(ct) = ct {
                ct.matrix4_col_major(bsphere.mat.to_slice())
            } else {
                bsphere.mat.to_slice()
            };
            let center = [
                bsphere.sphere.c.0.x,
                bsphere.sphere.c.0.y,
                bsphere.sphere.c.0.z,
            ];
            let center = if let Some(ct) = ct {
                ct.extras_position(center)
            } else {
                center
            };
            let node = gltf_json::Node {
                camera: None,
                children: None,
                extensions: None,
                matrix: Some(mat),
                mesh: None,
                name: Some(format!("BoundingSphere{}", bsphere.id)),
                rotation: None,
                scale: None,
                skin: None,
                translation: None,
                weights: None,
                extras: Some(
                    RawValue::from_string(
                        format!(
                            r#"{{"radius":{},"center":[{},{},{}],"type":"bounding_sphere","id":{},"mesh_index":{}}}"#,
                            bsphere.sphere.r,
                            center[0],
                            center[1],
                            center[2],
                            bsphere.id,
                            mesh_index
                        )
                    ).unwrap()
                ),
            };

            nodes.push(node);
        }

        // Bounding boxes
        for bbox in helper_data.bbox_seq.iter() {
            let mat = if let Some(ct) = ct {
                ct.matrix4_col_major(bbox.mat.to_slice())
            } else {
                bbox.mat.to_slice()
            };
            let center = [bbox._box.c.0.x, bbox._box.c.0.y, bbox._box.c.0.z];
            let extents = [bbox._box.r.0.x, bbox._box.r.0.y, bbox._box.r.0.z];
            let center = if let Some(ct) = ct {
                ct.extras_position(center)
            } else {
                center
            };
            let extents = if let Some(ct) = ct {
                ct.scale(extents)
            } else {
                extents
            };
            let node = gltf_json::Node {
                camera: None,
                children: None,
                extensions: None,
                matrix: Some(mat),
                mesh: None,
                name: Some(format!("BoundingBox{}", bbox.id)),
                rotation: None,
                scale: None,
                skin: None,
                translation: None,
                weights: None,
                extras: Some(
                    RawValue::from_string(format!(
                        r#"{{"type":"bounding_box","id":{},"mesh_index":{},"center":[{},{},{}],"extents":[{},{},{}]}}"#,
                        bbox.id,
                        mesh_index,
                        center[0],
                        center[1],
                        center[2],
                        extents[0],
                        extents[1],
                        extents[2]
                    ))
                    .unwrap(),
                ),
            };

            nodes.push(node);
        }

        nodes
    }

    /// Get glTF helper nodes without mesh association (legacy, uses mesh_index 0)
    pub fn get_gltf_helper_nodes(&self) -> Vec<gltf_json::Node> {
        self.get_gltf_helper_nodes_for_mesh(0, None)
    }

    pub fn from_file(file_path: PathBuf) -> anyhow::Result<Self> {
        super::lgo_loader::load_lgo(&file_path).map_err(|e| {
            let size = std::fs::metadata(&file_path).map(|m| m.len()).unwrap_or(0);
            anyhow::anyhow!(
                "Failed to parse LGO '{}' ({} bytes, possibly corrupted or truncated): {}",
                file_path.display(),
                size,
                e
            )
        })
    }

    pub fn from_gltf(
        gltf: &Document,
        buffers: &Vec<buffer::Data>,
        images: &Vec<image::Data>,
        model_id: u32,
        bone_file: &crate::animation::character::LwBoneFile,
    ) -> anyhow::Result<Self> {
        let pko_metadata = Self::pko_metadata_from_first_mesh(gltf);
        let material_seq =
            texture::CharMaterialTextureInfo::from_gltf(gltf, buffers, images, model_id, None)?;
        let mtl_size = std::mem::size_of::<u32>()
            + material_seq
                .iter()
                .map(CharMaterialTextureInfo::binary_size)
                .sum::<usize>();
        let mesh = CharacterMeshInfo::from_gltf(gltf, buffers, images, bone_file)?;
        let coordinate_restore =
            Self::document_needs_pko_coordinate_restore(gltf).then(CoordTransform::new);
        let coordinate_restore = coordinate_restore.as_ref();
        let mut helper_data = HelperData {
            _type: 32,
            bsphere_num: 0,
            bsphere_seq: vec![],
            dummy_num: 0,
            dummy_seq: vec![],
            box_num: 0,
            box_seq: vec![],
            mesh_num: 0,
            mesh_seq: vec![],
            bbox_num: 0,
            bbox_seq: vec![],
        };

        #[derive(Deserialize)]
        struct HelperDataExtras {
            radius: Option<f32>,
            id: u32,
            r#type: String,
            center: Option<[f32; 3]>,
            extents: Option<[f32; 3]>,
            box_type: Option<u32>,
            state: Option<u32>,
            name_bytes: Option<Vec<u8>>,
            mesh_type: Option<u32>,
            sub_type: Option<u32>,
            box_center: Option<[f32; 3]>,
            box_extents: Option<[f32; 3]>,
            vertices: Option<Vec<[f32; 3]>>,
            faces: Option<Vec<PkoHelperMeshFaceExtras>>,
            parent_type: Option<u32>,
            parent_id: Option<u32>,
            mat_local: Option<[f32; 16]>,
        }

        for node in gltf.nodes() {
            if node.extras().is_some() {
                let extras = node.extras().as_ref().unwrap();
                let extras_data = serde_json::from_str::<HelperDataExtras>(extras.get());
                if extras_data.is_ok() {
                    let extras_data = extras_data.unwrap();
                    match extras_data.r#type.as_str() {
                        "dummy" => {
                            let (Some(parent_type), Some(parent_id), Some(mat_local)) = (
                                extras_data.parent_type,
                                extras_data.parent_id,
                                extras_data.mat_local,
                            ) else {
                                continue;
                            };
                            let mat_array: [[f32; 4]; 4] = node.transform().matrix();
                            let mat = LwMatrix44(Matrix4::new(
                                mat_array[0][0],
                                mat_array[0][1],
                                mat_array[0][2],
                                mat_array[0][3],
                                mat_array[1][0],
                                mat_array[1][1],
                                mat_array[1][2],
                                mat_array[1][3],
                                mat_array[2][0],
                                mat_array[2][1],
                                mat_array[2][2],
                                mat_array[2][3],
                                mat_array[3][0],
                                mat_array[3][1],
                                mat_array[3][2],
                                mat_array[3][3],
                            ));
                            let mat = Self::restore_matrix44_from_gltf(mat, coordinate_restore);
                            let mat_local = Self::restore_matrix44_from_gltf(
                                LwMatrix44::from_slice(&mat_local),
                                coordinate_restore,
                            );

                            helper_data._type |= HELPER_TYPE_DUMMY;
                            helper_data.dummy_num += 1;
                            helper_data.dummy_seq.push(HelperDummyInfo {
                                id: extras_data.id,
                                mat,
                                mat_local,
                                parent_type,
                                parent_id,
                            });
                        }
                        "box" => {
                            let (Some(center), Some(extents), Some(box_type), Some(state)) = (
                                extras_data.center,
                                extras_data.extents,
                                extras_data.box_type,
                                extras_data.state,
                            ) else {
                                continue;
                            };
                            let mat_array: [[f32; 4]; 4] = node.transform().matrix();
                            let mat = LwMatrix44(Matrix4::new(
                                mat_array[0][0],
                                mat_array[0][1],
                                mat_array[0][2],
                                mat_array[0][3],
                                mat_array[1][0],
                                mat_array[1][1],
                                mat_array[1][2],
                                mat_array[1][3],
                                mat_array[2][0],
                                mat_array[2][1],
                                mat_array[2][2],
                                mat_array[2][3],
                                mat_array[3][0],
                                mat_array[3][1],
                                mat_array[3][2],
                                mat_array[3][3],
                            ));
                            let mat = Self::restore_matrix44_from_gltf(mat, coordinate_restore);
                            let center =
                                Self::restore_position_from_gltf(center, coordinate_restore);
                            let extents =
                                Self::restore_position_from_gltf(extents, coordinate_restore);

                            helper_data._type |= HELPER_TYPE_BOX;
                            helper_data.box_num += 1;
                            helper_data.box_seq.push(HelperBoxInfo {
                                id: extras_data.id,
                                _type: box_type,
                                state,
                                _box: LwBox {
                                    c: LwVector3(Vector3::new(center[0], center[1], center[2])),
                                    r: LwVector3(Vector3::new(extents[0], extents[1], extents[2])),
                                },
                                mat,
                                name: Self::fixed_name_from_bytes(extras_data.name_bytes),
                            });
                        }
                        "mesh" => {
                            let (
                                Some(mesh_type),
                                Some(sub_type),
                                Some(state),
                                Some(box_center),
                                Some(box_extents),
                                Some(vertices),
                                Some(faces),
                            ) = (
                                extras_data.mesh_type,
                                extras_data.sub_type,
                                extras_data.state,
                                extras_data.box_center,
                                extras_data.box_extents,
                                extras_data.vertices,
                                extras_data.faces,
                            )
                            else {
                                continue;
                            };
                            let mat_array: [[f32; 4]; 4] = node.transform().matrix();
                            let mat = LwMatrix44(Matrix4::new(
                                mat_array[0][0],
                                mat_array[0][1],
                                mat_array[0][2],
                                mat_array[0][3],
                                mat_array[1][0],
                                mat_array[1][1],
                                mat_array[1][2],
                                mat_array[1][3],
                                mat_array[2][0],
                                mat_array[2][1],
                                mat_array[2][2],
                                mat_array[2][3],
                                mat_array[3][0],
                                mat_array[3][1],
                                mat_array[3][2],
                                mat_array[3][3],
                            ));
                            let mat = Self::restore_matrix44_from_gltf(mat, coordinate_restore);

                            helper_data._type |= HELPER_TYPE_MESH;
                            helper_data.mesh_num += 1;
                            helper_data.mesh_seq.push(Self::helper_mesh_from_extras(
                                extras_data.id,
                                mesh_type,
                                sub_type,
                                state,
                                extras_data.name_bytes,
                                box_center,
                                box_extents,
                                vertices,
                                faces,
                                mat,
                                coordinate_restore,
                            ));
                        }
                        "bounding_sphere" => {
                            let (Some(center), Some(radius)) =
                                (extras_data.center, extras_data.radius)
                            else {
                                continue;
                            };
                            // Get the full transformation matrix from the node
                            let mat_array: [[f32; 4]; 4] = node.transform().matrix();
                            let mat = LwMatrix44(Matrix4::new(
                                mat_array[0][0],
                                mat_array[0][1],
                                mat_array[0][2],
                                mat_array[0][3],
                                mat_array[1][0],
                                mat_array[1][1],
                                mat_array[1][2],
                                mat_array[1][3],
                                mat_array[2][0],
                                mat_array[2][1],
                                mat_array[2][2],
                                mat_array[2][3],
                                mat_array[3][0],
                                mat_array[3][1],
                                mat_array[3][2],
                                mat_array[3][3],
                            ));
                            let mat = Self::restore_matrix44_from_gltf(mat, coordinate_restore);
                            let center =
                                Self::restore_position_from_gltf(center, coordinate_restore);

                            helper_data._type |= HELPER_TYPE_BSPHERE;
                            helper_data.bsphere_num += 1;
                            helper_data.bsphere_seq.push(BoundingSphereInfo {
                                id: extras_data.id,
                                sphere: LwSphere {
                                    c: LwVector3(Vector3::new(center[0], center[1], center[2])),
                                    r: radius,
                                },
                                mat,
                            });
                        }
                        "bounding_box" => {
                            let (Some(center), Some(extents)) =
                                (extras_data.center, extras_data.extents)
                            else {
                                continue;
                            };
                            let mat_array: [[f32; 4]; 4] = node.transform().matrix();
                            let mat = LwMatrix44(Matrix4::new(
                                mat_array[0][0],
                                mat_array[0][1],
                                mat_array[0][2],
                                mat_array[0][3],
                                mat_array[1][0],
                                mat_array[1][1],
                                mat_array[1][2],
                                mat_array[1][3],
                                mat_array[2][0],
                                mat_array[2][1],
                                mat_array[2][2],
                                mat_array[2][3],
                                mat_array[3][0],
                                mat_array[3][1],
                                mat_array[3][2],
                                mat_array[3][3],
                            ));
                            let mat = Self::restore_matrix44_from_gltf(mat, coordinate_restore);
                            let center =
                                Self::restore_position_from_gltf(center, coordinate_restore);
                            let extents =
                                Self::restore_position_from_gltf(extents, coordinate_restore);

                            helper_data._type |= HELPER_TYPE_BBOX;
                            helper_data.bbox_num += 1;
                            helper_data.bbox_seq.push(BoundingBoxInfo {
                                id: extras_data.id,
                                _box: LwBox {
                                    c: LwVector3(Vector3::new(center[0], center[1], center[2])),
                                    r: LwVector3(Vector3::new(extents[0], extents[1], extents[2])),
                                },
                                mat,
                            });
                        }
                        _ => {}
                    };
                }
            }
        }

        let helper_size = helper_data.get_size();
        let geom_header = CharGeoModelInfoHeader {
            id: 0,
            parent_id: LW_INVALID_INDEX,
            anim_size: 0, // TODO: check if there are any models with animations present, could not find any
            _type: GeomObjType::Generic as u32,
            mat_local: LwMatrix44(Matrix4::identity()),
            rcci: RenderCtrlCreateInfo {
                ctrl_id: LW_RENDERCTRL_VS_VERTEXBLEND,
                decl_id: 12,
                vs_id: 2,
                ps_id: LW_INVALID_INDEX,
            },
            helper_size,
            mtl_size: mtl_size as u32,
            mesh_size: mesh.get_size(),
            state_ctrl: StateCtrl {
                // most default values seem to be "enabled" and "visible"
                // i found a few that were had "transparent" as true as well
                // but not sure how to decide that right now, so will figure that out later
                _state_seq: [1, 1, 0, 0, 0, 0, 0, 0],
            },
        };

        let mut model = CharacterGeometricModel {
            version: EXP_OBJ_VERSION_1_0_0_4,
            header: geom_header,
            old_version: 0,
            material_num: 1, // TODO: hardcoding this as 1 for now, need to see how it works for all models
            material_seq: Some(material_seq),
            mesh_info: Some(mesh),
            helper_data: Some(helper_data),
            animation: None,
            bone_animation: None,
            texuv_anims: Vec::new(),
            teximg_anims: Vec::new(),
            mtlopac_anims: Vec::new(),
        };
        model.apply_pko_metadata(pko_metadata.as_ref());

        Ok(model)
    }

    /// Import a specific primitive from a glTF document as a CharacterGeometricModel
    /// This is used for multi-part models where each primitive becomes a separate LGO file
    pub fn from_gltf_primitive(
        gltf: &Document,
        buffers: &Vec<buffer::Data>,
        images: &Vec<image::Data>,
        model_id: u32,
        bone_file: &crate::animation::character::LwBoneFile,
        primitive_index: usize,
    ) -> anyhow::Result<Self> {
        Self::from_gltf_primitive_with_texture_dir(
            gltf,
            buffers,
            images,
            model_id,
            bone_file,
            primitive_index,
            None,
        )
    }

    pub fn from_gltf_primitive_with_texture_dir(
        gltf: &Document,
        buffers: &Vec<buffer::Data>,
        images: &Vec<image::Data>,
        model_id: u32,
        bone_file: &crate::animation::character::LwBoneFile,
        primitive_index: usize,
        texture_output_dir: Option<&Path>,
    ) -> anyhow::Result<Self> {
        let pko_metadata = Self::pko_metadata_from_primitive_index(gltf, primitive_index);
        // For multi-part models, each part gets its own material
        // The material is determined by the primitive's material index
        let material_seq = texture::CharMaterialTextureInfo::from_gltf_primitive(
            gltf,
            buffers,
            images,
            model_id,
            primitive_index,
            texture_output_dir,
        )?;

        let mtl_size = std::mem::size_of::<u32>()
            + material_seq
                .iter()
                .map(CharMaterialTextureInfo::binary_size)
                .sum::<usize>();

        let mesh = super::mesh::CharacterMeshInfo::from_gltf_primitive(
            gltf,
            buffers,
            images,
            bone_file,
            primitive_index,
        )?;

        let helper_mesh_index =
            Self::mesh_index_for_primitive_index(gltf, primitive_index).unwrap_or(primitive_index);
        let helper_data = Self::extract_helper_data_for_mesh(gltf, helper_mesh_index);

        let helper_size = helper_data.get_size();
        let geom_header = CharGeoModelInfoHeader {
            id: 0,
            parent_id: LW_INVALID_INDEX,
            anim_size: 0,
            _type: GeomObjType::Generic as u32,
            mat_local: LwMatrix44(Matrix4::identity()),
            rcci: RenderCtrlCreateInfo {
                ctrl_id: LW_RENDERCTRL_VS_VERTEXBLEND,
                decl_id: 12,
                vs_id: 2,
                ps_id: LW_INVALID_INDEX,
            },
            helper_size,
            mtl_size: mtl_size as u32,
            mesh_size: mesh.get_size(),
            state_ctrl: StateCtrl {
                _state_seq: [1, 1, 0, 0, 0, 0, 0, 0],
            },
        };

        let mut model = CharacterGeometricModel {
            version: EXP_OBJ_VERSION_1_0_0_4,
            header: geom_header,
            old_version: 0,
            material_num: 1,
            material_seq: Some(material_seq),
            mesh_info: Some(mesh),
            helper_data: Some(helper_data),
            animation: None,
            bone_animation: None,
            texuv_anims: Vec::new(),
            teximg_anims: Vec::new(),
            mtlopac_anims: Vec::new(),
        };
        model.apply_pko_metadata(pko_metadata.as_ref());

        Ok(model)
    }

    /// Import a specific mesh from a glTF document as a CharacterGeometricModel
    /// This is the preferred method - each mesh becomes a separate LGO file
    /// Each mesh is expected to have exactly one primitive (idiomatic glTF structure)
    pub fn from_gltf_mesh(
        gltf: &Document,
        buffers: &Vec<buffer::Data>,
        images: &Vec<image::Data>,
        model_id: u32,
        bone_file: &crate::animation::character::LwBoneFile,
        mesh_index: usize,
    ) -> anyhow::Result<Self> {
        Self::from_gltf_mesh_with_texture_dir(
            gltf, buffers, images, model_id, bone_file, mesh_index, None,
        )
    }

    pub fn from_gltf_mesh_with_texture_dir(
        gltf: &Document,
        buffers: &Vec<buffer::Data>,
        images: &Vec<image::Data>,
        model_id: u32,
        bone_file: &crate::animation::character::LwBoneFile,
        mesh_index: usize,
        texture_output_dir: Option<&Path>,
    ) -> anyhow::Result<Self> {
        let pko_metadata = Self::pko_metadata_from_mesh_index(gltf, mesh_index);
        // Get material from the mesh's first primitive
        let material_seq = texture::CharMaterialTextureInfo::from_gltf_mesh(
            gltf,
            buffers,
            images,
            model_id,
            mesh_index,
            texture_output_dir,
        )?;

        let mtl_size = std::mem::size_of::<u32>()
            + material_seq
                .iter()
                .map(CharMaterialTextureInfo::binary_size)
                .sum::<usize>();

        let mesh = super::mesh::CharacterMeshInfo::from_gltf_mesh(
            gltf, buffers, images, bone_file, mesh_index,
        )?;

        // Extract helper data (bounding spheres, etc.) for this specific mesh
        let helper_data = Self::extract_helper_data_for_mesh(gltf, mesh_index);

        let helper_size = helper_data.get_size();
        let geom_header = CharGeoModelInfoHeader {
            id: 0,
            parent_id: LW_INVALID_INDEX,
            anim_size: 0,
            _type: GeomObjType::Generic as u32,
            mat_local: LwMatrix44(Matrix4::identity()),
            rcci: RenderCtrlCreateInfo {
                ctrl_id: LW_RENDERCTRL_VS_VERTEXBLEND,
                decl_id: 12,
                vs_id: 2,
                ps_id: LW_INVALID_INDEX,
            },
            helper_size,
            mtl_size: mtl_size as u32,
            mesh_size: mesh.get_size(),
            state_ctrl: StateCtrl {
                _state_seq: [1, 1, 0, 0, 0, 0, 0, 0],
            },
        };

        let mut model = CharacterGeometricModel {
            version: EXP_OBJ_VERSION_1_0_0_4,
            header: geom_header,
            old_version: 0,
            material_num: 1,
            material_seq: Some(material_seq),
            mesh_info: Some(mesh),
            helper_data: Some(helper_data),
            animation: None,
            bone_animation: None,
            texuv_anims: Vec::new(),
            teximg_anims: Vec::new(),
            mtlopac_anims: Vec::new(),
        };
        model.apply_pko_metadata(pko_metadata.as_ref());

        Ok(model)
    }

    /// Extract helper data (bounding spheres, boxes, etc.) for a specific mesh index
    fn extract_helper_data_for_mesh(gltf: &Document, mesh_index: usize) -> HelperData {
        let coordinate_restore =
            Self::document_needs_pko_coordinate_restore(gltf).then(CoordTransform::new);
        let coordinate_restore = coordinate_restore.as_ref();
        let mut helper_data = HelperData {
            _type: 32,
            bsphere_num: 0,
            bsphere_seq: vec![],
            dummy_num: 0,
            dummy_seq: vec![],
            box_num: 0,
            box_seq: vec![],
            mesh_num: 0,
            mesh_seq: vec![],
            bbox_num: 0,
            bbox_seq: vec![],
        };

        #[derive(Deserialize)]
        struct HelperDataExtras {
            radius: Option<f32>,
            id: u32,
            r#type: String,
            center: Option<[f32; 3]>,
            extents: Option<[f32; 3]>,
            box_type: Option<u32>,
            state: Option<u32>,
            name_bytes: Option<Vec<u8>>,
            mesh_type: Option<u32>,
            sub_type: Option<u32>,
            box_center: Option<[f32; 3]>,
            box_extents: Option<[f32; 3]>,
            vertices: Option<Vec<[f32; 3]>>,
            faces: Option<Vec<PkoHelperMeshFaceExtras>>,
            parent_type: Option<u32>,
            parent_id: Option<u32>,
            mat_local: Option<[f32; 16]>,
            #[serde(default)]
            mesh_index: Option<usize>,
        }

        for node in gltf.nodes() {
            if let Some(extras) = node.extras() {
                if let Ok(extras_data) = serde_json::from_str::<HelperDataExtras>(extras.get()) {
                    // Only include helpers that belong to this mesh (or have no mesh_index for backwards compatibility)
                    let belongs_to_mesh = extras_data
                        .mesh_index
                        .map(|idx| idx == mesh_index)
                        .unwrap_or(mesh_index == 0); // Default to mesh 0 for legacy files

                    if !belongs_to_mesh {
                        continue;
                    }

                    match extras_data.r#type.as_str() {
                        "dummy" => {
                            let (Some(parent_type), Some(parent_id), Some(mat_local)) = (
                                extras_data.parent_type,
                                extras_data.parent_id,
                                extras_data.mat_local,
                            ) else {
                                continue;
                            };
                            let mat_array: [[f32; 4]; 4] = node.transform().matrix();
                            let mat = LwMatrix44(Matrix4::new(
                                mat_array[0][0],
                                mat_array[0][1],
                                mat_array[0][2],
                                mat_array[0][3],
                                mat_array[1][0],
                                mat_array[1][1],
                                mat_array[1][2],
                                mat_array[1][3],
                                mat_array[2][0],
                                mat_array[2][1],
                                mat_array[2][2],
                                mat_array[2][3],
                                mat_array[3][0],
                                mat_array[3][1],
                                mat_array[3][2],
                                mat_array[3][3],
                            ));
                            let mat = Self::restore_matrix44_from_gltf(mat, coordinate_restore);
                            let mat_local = Self::restore_matrix44_from_gltf(
                                LwMatrix44::from_slice(&mat_local),
                                coordinate_restore,
                            );

                            helper_data._type |= HELPER_TYPE_DUMMY;
                            helper_data.dummy_num += 1;
                            helper_data.dummy_seq.push(HelperDummyInfo {
                                id: extras_data.id,
                                mat,
                                mat_local,
                                parent_type,
                                parent_id,
                            });
                        }
                        "box" => {
                            let (Some(center), Some(extents), Some(box_type), Some(state)) = (
                                extras_data.center,
                                extras_data.extents,
                                extras_data.box_type,
                                extras_data.state,
                            ) else {
                                continue;
                            };
                            let mat_array: [[f32; 4]; 4] = node.transform().matrix();
                            let mat = LwMatrix44(Matrix4::new(
                                mat_array[0][0],
                                mat_array[0][1],
                                mat_array[0][2],
                                mat_array[0][3],
                                mat_array[1][0],
                                mat_array[1][1],
                                mat_array[1][2],
                                mat_array[1][3],
                                mat_array[2][0],
                                mat_array[2][1],
                                mat_array[2][2],
                                mat_array[2][3],
                                mat_array[3][0],
                                mat_array[3][1],
                                mat_array[3][2],
                                mat_array[3][3],
                            ));
                            let mat = Self::restore_matrix44_from_gltf(mat, coordinate_restore);
                            let center =
                                Self::restore_position_from_gltf(center, coordinate_restore);
                            let extents =
                                Self::restore_position_from_gltf(extents, coordinate_restore);

                            helper_data._type |= HELPER_TYPE_BOX;
                            helper_data.box_num += 1;
                            helper_data.box_seq.push(HelperBoxInfo {
                                id: extras_data.id,
                                _type: box_type,
                                state,
                                _box: LwBox {
                                    c: LwVector3(Vector3::new(center[0], center[1], center[2])),
                                    r: LwVector3(Vector3::new(extents[0], extents[1], extents[2])),
                                },
                                mat,
                                name: Self::fixed_name_from_bytes(extras_data.name_bytes),
                            });
                        }
                        "mesh" => {
                            let (
                                Some(mesh_type),
                                Some(sub_type),
                                Some(state),
                                Some(box_center),
                                Some(box_extents),
                                Some(vertices),
                                Some(faces),
                            ) = (
                                extras_data.mesh_type,
                                extras_data.sub_type,
                                extras_data.state,
                                extras_data.box_center,
                                extras_data.box_extents,
                                extras_data.vertices,
                                extras_data.faces,
                            )
                            else {
                                continue;
                            };
                            let mat_array: [[f32; 4]; 4] = node.transform().matrix();
                            let mat = LwMatrix44(Matrix4::new(
                                mat_array[0][0],
                                mat_array[0][1],
                                mat_array[0][2],
                                mat_array[0][3],
                                mat_array[1][0],
                                mat_array[1][1],
                                mat_array[1][2],
                                mat_array[1][3],
                                mat_array[2][0],
                                mat_array[2][1],
                                mat_array[2][2],
                                mat_array[2][3],
                                mat_array[3][0],
                                mat_array[3][1],
                                mat_array[3][2],
                                mat_array[3][3],
                            ));
                            let mat = Self::restore_matrix44_from_gltf(mat, coordinate_restore);

                            helper_data._type |= HELPER_TYPE_MESH;
                            helper_data.mesh_num += 1;
                            helper_data.mesh_seq.push(Self::helper_mesh_from_extras(
                                extras_data.id,
                                mesh_type,
                                sub_type,
                                state,
                                extras_data.name_bytes,
                                box_center,
                                box_extents,
                                vertices,
                                faces,
                                mat,
                                coordinate_restore,
                            ));
                        }
                        "bounding_sphere" => {
                            let (Some(center), Some(radius)) =
                                (extras_data.center, extras_data.radius)
                            else {
                                continue;
                            };
                            // Get the full transformation matrix from the node
                            let mat_array: [[f32; 4]; 4] = node.transform().matrix();
                            let mat = LwMatrix44(Matrix4::new(
                                mat_array[0][0],
                                mat_array[0][1],
                                mat_array[0][2],
                                mat_array[0][3],
                                mat_array[1][0],
                                mat_array[1][1],
                                mat_array[1][2],
                                mat_array[1][3],
                                mat_array[2][0],
                                mat_array[2][1],
                                mat_array[2][2],
                                mat_array[2][3],
                                mat_array[3][0],
                                mat_array[3][1],
                                mat_array[3][2],
                                mat_array[3][3],
                            ));
                            let mat = Self::restore_matrix44_from_gltf(mat, coordinate_restore);
                            let center =
                                Self::restore_position_from_gltf(center, coordinate_restore);

                            helper_data._type |= HELPER_TYPE_BSPHERE;
                            helper_data.bsphere_num += 1;
                            helper_data.bsphere_seq.push(BoundingSphereInfo {
                                id: extras_data.id,
                                sphere: LwSphere {
                                    c: LwVector3(Vector3::new(center[0], center[1], center[2])),
                                    r: radius,
                                },
                                mat,
                            });
                        }
                        "bounding_box" => {
                            let (Some(center), Some(extents)) =
                                (extras_data.center, extras_data.extents)
                            else {
                                continue;
                            };
                            let mat_array: [[f32; 4]; 4] = node.transform().matrix();
                            let mat = LwMatrix44(Matrix4::new(
                                mat_array[0][0],
                                mat_array[0][1],
                                mat_array[0][2],
                                mat_array[0][3],
                                mat_array[1][0],
                                mat_array[1][1],
                                mat_array[1][2],
                                mat_array[1][3],
                                mat_array[2][0],
                                mat_array[2][1],
                                mat_array[2][2],
                                mat_array[2][3],
                                mat_array[3][0],
                                mat_array[3][1],
                                mat_array[3][2],
                                mat_array[3][3],
                            ));
                            let mat = Self::restore_matrix44_from_gltf(mat, coordinate_restore);
                            let center =
                                Self::restore_position_from_gltf(center, coordinate_restore);
                            let extents =
                                Self::restore_position_from_gltf(extents, coordinate_restore);

                            helper_data._type |= HELPER_TYPE_BBOX;
                            helper_data.bbox_num += 1;
                            helper_data.bbox_seq.push(BoundingBoxInfo {
                                id: extras_data.id,
                                _box: LwBox {
                                    c: LwVector3(Vector3::new(center[0], center[1], center[2])),
                                    r: LwVector3(Vector3::new(extents[0], extents[1], extents[2])),
                                },
                                mat,
                            });
                        }
                        _ => {}
                    }
                }
            }
        }

        helper_data
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gltf_doc(json: &str) -> Document {
        let root = gltf_json::deserialize::from_str(json).expect("deserialize glTF JSON");
        Document::from_json(root).expect("create glTF document")
    }

    fn assert_json_array3_eq(value: &serde_json::Value, expected: [f64; 3]) {
        let actual = value.as_array().expect("array");
        assert_eq!(actual.len(), 3);
        for (actual, expected) in actual.iter().zip(expected) {
            assert_eq!(actual.as_f64().expect("number"), expected);
        }
    }

    fn minimal_model_with_helper_data(helper_data: HelperData) -> CharacterGeometricModel {
        CharacterGeometricModel {
            version: EXP_OBJ_VERSION_1_0_0_4,
            header: CharGeoModelInfoHeader {
                id: 0,
                parent_id: LW_INVALID_INDEX,
                _type: GeomObjType::Generic as u32,
                mat_local: LwMatrix44(Matrix4::identity()),
                rcci: RenderCtrlCreateInfo {
                    ctrl_id: LW_RENDERCTRL_VS_VERTEXBLEND,
                    decl_id: 12,
                    vs_id: 2,
                    ps_id: LW_INVALID_INDEX,
                },
                state_ctrl: StateCtrl {
                    _state_seq: [1, 1, 0, 0, 0, 0, 0, 0],
                },
                mtl_size: 0,
                mesh_size: 0,
                helper_size: helper_data.get_size(),
                anim_size: 0,
            },
            old_version: 0,
            material_num: 0,
            material_seq: None,
            mesh_info: None,
            helper_data: Some(helper_data),
            animation: None,
            bone_animation: None,
            texuv_anims: Vec::new(),
            teximg_anims: Vec::new(),
            mtlopac_anims: Vec::new(),
        }
    }

    #[test]
    fn pko_model_metadata_roundtrips_through_gltf_mesh_extras() {
        let helper_data = HelperData {
            _type: HELPER_TYPE_BBOX,
            dummy_num: 0,
            dummy_seq: Vec::new(),
            box_num: 0,
            box_seq: Vec::new(),
            mesh_num: 0,
            mesh_seq: Vec::new(),
            bbox_num: 1,
            bbox_seq: vec![BoundingBoxInfo {
                id: 1,
                _box: LwBox {
                    c: LwVector3(Vector3::new(1.0, 2.0, 3.0)),
                    r: LwVector3(Vector3::new(4.0, 5.0, 6.0)),
                },
                mat: LwMatrix44(Matrix4::identity()),
            }],
            bsphere_num: 0,
            bsphere_seq: Vec::new(),
        };
        let mut source = minimal_model_with_helper_data(helper_data);
        source.version = 4101;
        source.old_version = 4099;
        source.material_num = 3;
        source.header.id = 17;
        source.header.parent_id = 23;
        source.header._type = GeomObjType::BB2 as u32;
        source.header.mat_local = LwMatrix44::from_slice(&[
            1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0,
        ]);
        source.header.rcci = RenderCtrlCreateInfo {
            ctrl_id: 31,
            decl_id: 32,
            vs_id: 33,
            ps_id: 34,
        };
        source.header.state_ctrl = StateCtrl {
            _state_seq: [1, 0, 1, 0, 1, 0, 1, 0],
        };
        source.header.mtl_size = 101;
        source.header.mesh_size = 202;
        source.header.helper_size = 303;
        source.header.anim_size = 404;
        let extras = source.pko_metadata_extras().expect("PKO metadata extras");
        let doc = gltf_doc(&format!(
            r#"{{
                "asset": {{ "version": "2.0" }},
                "buffers": [{{ "byteLength": 0 }}],
                "bufferViews": [{{ "buffer": 0, "byteLength": 0 }}],
                "accessors": [{{
                    "bufferView": 0,
                    "componentType": 5126,
                    "count": 0,
                    "type": "VEC3",
                    "min": [0.0, 0.0, 0.0],
                    "max": [0.0, 0.0, 0.0]
                }}],
                "meshes": [{{
                    "primitives": [{{ "attributes": {{ "POSITION": 0 }} }}],
                    "extras": {}
                }}]
            }}"#,
            extras.get()
        ));
        let metadata = CharacterGeometricModel::pko_metadata_from_mesh_index(&doc, 0)
            .expect("read PKO metadata from mesh extras");
        let mut target = minimal_model_with_helper_data(HelperData {
            _type: 0,
            dummy_num: 0,
            dummy_seq: Vec::new(),
            box_num: 0,
            box_seq: Vec::new(),
            mesh_num: 0,
            mesh_seq: Vec::new(),
            bbox_num: 0,
            bbox_seq: Vec::new(),
            bsphere_num: 0,
            bsphere_seq: Vec::new(),
        });

        target.apply_pko_metadata(Some(&metadata));

        assert_eq!(target.version, 4101);
        assert_eq!(target.old_version, 4099);
        assert_eq!(target.material_num, 3);
        assert_eq!(target.header.id, 17);
        assert_eq!(target.header.parent_id, 23);
        assert_eq!(target.header._type, GeomObjType::BB2 as u32);
        assert_eq!(
            target.header.mat_local.to_slice(),
            source.header.mat_local.to_slice()
        );
        assert_eq!(target.header.rcci.ctrl_id, 31);
        assert_eq!(target.header.rcci.decl_id, 32);
        assert_eq!(target.header.rcci.vs_id, 33);
        assert_eq!(target.header.rcci.ps_id, 34);
        assert_eq!(
            target.header.state_ctrl._state_seq,
            [1, 0, 1, 0, 1, 0, 1, 0]
        );
        assert_eq!(target.header.mtl_size, 101);
        assert_eq!(target.header.mesh_size, 202);
        assert_eq!(target.header.helper_size, 303);
        assert_eq!(target.header.anim_size, 404);
    }

    #[test]
    fn get_gltf_helper_nodes_for_mesh_exports_bounding_box_helpers() {
        let helper_data = HelperData {
            _type: HELPER_TYPE_BBOX,
            dummy_num: 0,
            dummy_seq: Vec::new(),
            box_num: 0,
            box_seq: Vec::new(),
            mesh_num: 0,
            mesh_seq: Vec::new(),
            bbox_num: 1,
            bbox_seq: vec![BoundingBoxInfo {
                id: 7,
                _box: LwBox {
                    c: LwVector3(Vector3::new(1.0, 2.0, 3.0)),
                    r: LwVector3(Vector3::new(4.0, 5.0, 6.0)),
                },
                mat: LwMatrix44(Matrix4::identity()),
            }],
            bsphere_num: 0,
            bsphere_seq: Vec::new(),
        };
        let model = minimal_model_with_helper_data(helper_data);

        let nodes = model.get_gltf_helper_nodes_for_mesh(2, None);

        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].name.as_deref(), Some("BoundingBox7"));

        let extras = nodes[0].extras.as_ref().expect("helper extras");
        let json: serde_json::Value =
            serde_json::from_str(extras.get()).expect("parse helper extras");
        assert_eq!(json["type"], "bounding_box");
        assert_eq!(json["id"], 7);
        assert_eq!(json["mesh_index"], 2);
        assert_json_array3_eq(&json["center"], [1.0, 2.0, 3.0]);
        assert_json_array3_eq(&json["extents"], [4.0, 5.0, 6.0]);
    }

    #[test]
    fn get_gltf_helper_nodes_for_mesh_exports_bounding_sphere_helpers() {
        let helper_data = HelperData {
            _type: HELPER_TYPE_BSPHERE,
            dummy_num: 0,
            dummy_seq: Vec::new(),
            box_num: 0,
            box_seq: Vec::new(),
            mesh_num: 0,
            mesh_seq: Vec::new(),
            bbox_num: 0,
            bbox_seq: Vec::new(),
            bsphere_num: 1,
            bsphere_seq: vec![BoundingSphereInfo {
                id: 8,
                sphere: LwSphere {
                    c: LwVector3(Vector3::new(1.0, 2.0, 3.0)),
                    r: 7.5,
                },
                mat: LwMatrix44(Matrix4::identity()),
            }],
        };
        let model = minimal_model_with_helper_data(helper_data);

        let nodes = model.get_gltf_helper_nodes_for_mesh(2, None);

        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].name.as_deref(), Some("BoundingSphere8"));

        let extras = nodes[0].extras.as_ref().expect("helper extras");
        let json: serde_json::Value =
            serde_json::from_str(extras.get()).expect("parse helper extras");
        assert_eq!(json["type"], "bounding_sphere");
        assert_eq!(json["id"], 8);
        assert_eq!(json["mesh_index"], 2);
        assert_eq!(json["radius"].as_f64().expect("radius"), 7.5);
        assert_json_array3_eq(&json["center"], [1.0, 2.0, 3.0]);
    }

    #[test]
    fn get_gltf_helper_nodes_for_mesh_exports_box_helpers() {
        let mut name = [0u8; 32];
        name[..6].copy_from_slice(b"hitbox");
        let helper_data = HelperData {
            _type: HELPER_TYPE_BOX,
            dummy_num: 0,
            dummy_seq: Vec::new(),
            box_num: 1,
            box_seq: vec![HelperBoxInfo {
                id: 11,
                _type: 2,
                state: 3,
                _box: LwBox {
                    c: LwVector3(Vector3::new(1.0, 2.0, 3.0)),
                    r: LwVector3(Vector3::new(4.0, 5.0, 6.0)),
                },
                mat: LwMatrix44(Matrix4::identity()),
                name,
            }],
            mesh_num: 0,
            mesh_seq: Vec::new(),
            bbox_num: 0,
            bbox_seq: Vec::new(),
            bsphere_num: 0,
            bsphere_seq: Vec::new(),
        };
        let model = minimal_model_with_helper_data(helper_data);

        let nodes = model.get_gltf_helper_nodes_for_mesh(2, None);

        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].name.as_deref(), Some("Box11"));

        let extras = nodes[0].extras.as_ref().expect("helper extras");
        let json: serde_json::Value =
            serde_json::from_str(extras.get()).expect("parse helper extras");
        assert_eq!(json["type"], "box");
        assert_eq!(json["id"], 11);
        assert_eq!(json["box_type"], 2);
        assert_eq!(json["state"], 3);
        assert_eq!(json["mesh_index"], 2);
        assert_json_array3_eq(&json["center"], [1.0, 2.0, 3.0]);
        assert_json_array3_eq(&json["extents"], [4.0, 5.0, 6.0]);

        let name_bytes = json["name_bytes"].as_array().expect("name bytes");
        assert_eq!(name_bytes.len(), 32);
        assert_eq!(
            name_bytes[..6]
                .iter()
                .map(|value| value.as_u64().expect("byte"))
                .collect::<Vec<_>>(),
            vec![104, 105, 116, 98, 111, 120]
        );
        assert!(name_bytes[6..]
            .iter()
            .all(|value| value.as_u64().expect("byte") == 0));
    }

    #[test]
    fn get_gltf_helper_nodes_for_mesh_exports_mesh_helpers() {
        let mut name = [0u8; 32];
        name[..4].copy_from_slice(b"mesh");
        let helper_data = HelperData {
            _type: HELPER_TYPE_MESH,
            dummy_num: 0,
            dummy_seq: Vec::new(),
            box_num: 0,
            box_seq: Vec::new(),
            mesh_num: 1,
            mesh_seq: vec![HelperMeshInfo {
                id: 13,
                _type: 4,
                sub_type: 5,
                name,
                state: 6,
                mat: LwMatrix44(Matrix4::identity()),
                _box: LwBox {
                    c: LwVector3(Vector3::new(1.0, 2.0, 3.0)),
                    r: LwVector3(Vector3::new(4.0, 5.0, 6.0)),
                },
                vertex_num: 3,
                face_num: 1,
                vertex_seq: vec![
                    LwVector3(Vector3::new(0.0, 0.0, 0.0)),
                    LwVector3(Vector3::new(1.0, 0.0, 0.0)),
                    LwVector3(Vector3::new(0.0, 1.0, 0.0)),
                ],
                face_seq: vec![HelperMeshFaceInfo {
                    vertex: [0, 1, 2],
                    adj_face: [u32::MAX, u32::MAX, u32::MAX],
                    plane: LwPlane {
                        a: 0.0,
                        b: 0.0,
                        c: 1.0,
                        d: -2.0,
                    },
                    center: LwVector3(Vector3::new(0.25, 0.5, 0.75)),
                }],
            }],
            bbox_num: 0,
            bbox_seq: Vec::new(),
            bsphere_num: 0,
            bsphere_seq: Vec::new(),
        };
        let model = minimal_model_with_helper_data(helper_data);

        let nodes = model.get_gltf_helper_nodes_for_mesh(2, None);

        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].name.as_deref(), Some("HelperMesh13"));

        let extras = nodes[0].extras.as_ref().expect("helper extras");
        let json: serde_json::Value =
            serde_json::from_str(extras.get()).expect("parse helper extras");
        assert_eq!(json["type"], "mesh");
        assert_eq!(json["id"], 13);
        assert_eq!(json["mesh_type"], 4);
        assert_eq!(json["sub_type"], 5);
        assert_eq!(json["state"], 6);
        assert_eq!(json["mesh_index"], 2);
        assert_json_array3_eq(&json["box_center"], [1.0, 2.0, 3.0]);
        assert_json_array3_eq(&json["box_extents"], [4.0, 5.0, 6.0]);
        assert_json_array3_eq(&json["vertices"][1], [1.0, 0.0, 0.0]);

        let face = &json["faces"][0];
        assert_eq!(face["vertex"], serde_json::json!([0, 1, 2]));
        assert_eq!(
            face["adj_face"],
            serde_json::json!([u32::MAX, u32::MAX, u32::MAX])
        );
        assert_eq!(face["plane"], serde_json::json!([0.0, 0.0, 1.0, -2.0]));
        assert_json_array3_eq(&face["center"], [0.25, 0.5, 0.75]);

        let name_bytes = json["name_bytes"].as_array().expect("name bytes");
        assert_eq!(
            name_bytes[..4]
                .iter()
                .map(|value| value.as_u64().expect("byte"))
                .collect::<Vec<_>>(),
            vec![109, 101, 115, 104]
        );
    }

    #[test]
    fn extract_helper_data_for_mesh_imports_bounding_box_helpers() {
        let doc = gltf_doc(
            r#"{
                "asset": { "version": "2.0" },
                "nodes": [{
                    "name": "BoundingBox7",
                    "matrix": [
                        1.0, 0.0, 0.0, 0.0,
                        0.0, 1.0, 0.0, 0.0,
                        0.0, 0.0, 1.0, 0.0,
                        0.0, 0.0, 0.0, 1.0
                    ],
                    "extras": {
                        "type": "bounding_box",
                        "id": 7,
                        "mesh_index": 2,
                        "center": [1.0, 2.0, 3.0],
                        "extents": [4.0, 5.0, 6.0]
                    }
                }]
            }"#,
        );

        let helper_data = CharacterGeometricModel::extract_helper_data_for_mesh(&doc, 2);

        assert_eq!(helper_data.bbox_num, 1);
        assert_eq!(helper_data.bbox_seq.len(), 1);
        assert_eq!(
            helper_data._type & crate::character::helper::HELPER_TYPE_BBOX,
            crate::character::helper::HELPER_TYPE_BBOX
        );

        let bbox = &helper_data.bbox_seq[0];
        assert_eq!(bbox.id, 7);
        assert_eq!(bbox._box.c.0.x, 1.0);
        assert_eq!(bbox._box.c.0.y, 2.0);
        assert_eq!(bbox._box.c.0.z, 3.0);
        assert_eq!(bbox._box.r.0.x, 4.0);
        assert_eq!(bbox._box.r.0.y, 5.0);
        assert_eq!(bbox._box.r.0.z, 6.0);
    }

    #[test]
    fn bounding_box_helper_extras_roundtrip_standard_y_up_coordinates() {
        let helper_data = HelperData {
            _type: HELPER_TYPE_BBOX,
            dummy_num: 0,
            dummy_seq: Vec::new(),
            box_num: 0,
            box_seq: Vec::new(),
            mesh_num: 0,
            mesh_seq: Vec::new(),
            bbox_num: 1,
            bbox_seq: vec![BoundingBoxInfo {
                id: 7,
                _box: LwBox {
                    c: LwVector3(Vector3::new(1.0, 2.0, 3.0)),
                    r: LwVector3(Vector3::new(4.0, 5.0, 6.0)),
                },
                mat: LwMatrix44(Matrix4::identity()),
            }],
            bsphere_num: 0,
            bsphere_seq: Vec::new(),
        };
        let model = minimal_model_with_helper_data(helper_data);
        let ct = CoordTransform::new();

        let nodes = model.get_gltf_helper_nodes_for_mesh(2, Some(&ct));

        let extras = nodes[0].extras.as_ref().expect("helper extras");
        let json: serde_json::Value =
            serde_json::from_str(extras.get()).expect("parse helper extras");
        assert_json_array3_eq(&json["center"], [1.0, 3.0, 2.0]);
        assert_json_array3_eq(&json["extents"], [4.0, 6.0, 5.0]);

        let doc = gltf_doc(&format!(
            r#"{{
                "asset": {{ "version": "2.0" }},
                "nodes": [
                    {{ "name": "RootJoint" }},
                    {{
                        "name": "BoundingBox7",
                        "matrix": [
                            1.0, 0.0, 0.0, 0.0,
                            0.0, 1.0, 0.0, 0.0,
                            0.0, 0.0, 1.0, 0.0,
                            0.0, 0.0, 0.0, 1.0
                        ],
                        "extras": {}
                    }}
                ],
                "skins": [{{
                    "joints": [0],
                    "extras": {{
                        "pko_coordinate_space": "gltf_y_up_from_pko_lh_z_up"
                    }}
                }}]
            }}"#,
            extras.get()
        ));

        let helper_data = CharacterGeometricModel::extract_helper_data_for_mesh(&doc, 2);

        let bbox = &helper_data.bbox_seq[0];
        assert_eq!(bbox.id, 7);
        assert_eq!(bbox._box.c.0.x, 1.0);
        assert_eq!(bbox._box.c.0.y, 2.0);
        assert_eq!(bbox._box.c.0.z, 3.0);
        assert_eq!(bbox._box.r.0.x, 4.0);
        assert_eq!(bbox._box.r.0.y, 5.0);
        assert_eq!(bbox._box.r.0.z, 6.0);
    }

    #[test]
    fn extract_helper_data_for_mesh_imports_bounding_sphere_helpers() {
        let doc = gltf_doc(
            r#"{
                "asset": { "version": "2.0" },
                "nodes": [{
                    "name": "BoundingSphere8",
                    "matrix": [
                        1.0, 0.0, 0.0, 0.0,
                        0.0, 1.0, 0.0, 0.0,
                        0.0, 0.0, 1.0, 0.0,
                        7.0, 8.0, 9.0, 1.0
                    ],
                    "extras": {
                        "type": "bounding_sphere",
                        "id": 8,
                        "mesh_index": 2,
                        "center": [1.0, 2.0, 3.0],
                        "radius": 7.5
                    }
                }]
            }"#,
        );

        let helper_data = CharacterGeometricModel::extract_helper_data_for_mesh(&doc, 2);

        assert_eq!(helper_data.bsphere_num, 1);
        assert_eq!(helper_data.bsphere_seq.len(), 1);
        assert_eq!(
            helper_data._type & crate::character::helper::HELPER_TYPE_BSPHERE,
            crate::character::helper::HELPER_TYPE_BSPHERE
        );

        let bsphere = &helper_data.bsphere_seq[0];
        assert_eq!(bsphere.id, 8);
        assert_eq!(bsphere.sphere.c.0.x, 1.0);
        assert_eq!(bsphere.sphere.c.0.y, 2.0);
        assert_eq!(bsphere.sphere.c.0.z, 3.0);
        assert_eq!(bsphere.sphere.r, 7.5);
        assert_eq!(
            bsphere.mat.to_slice(),
            [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 7.0, 8.0, 9.0, 1.0]
        );
    }

    #[test]
    fn extract_helper_data_for_mesh_imports_dummy_helpers() {
        let doc = gltf_doc(
            r#"{
                "asset": { "version": "2.0" },
                "nodes": [{
                    "name": "Dummy9",
                    "matrix": [
                        1.0, 0.0, 0.0, 0.0,
                        0.0, 1.0, 0.0, 0.0,
                        0.0, 0.0, 1.0, 0.0,
                        7.0, 8.0, 9.0, 1.0
                    ],
                    "extras": {
                        "type": "dummy",
                        "id": 9,
                        "parent_type": 1,
                        "parent_id": 3,
                        "mesh_index": 2,
                        "mat_local": [
                            1.0, 0.0, 0.0, 0.0,
                            0.0, 1.0, 0.0, 0.0,
                            0.0, 0.0, 1.0, 0.0,
                            4.0, 5.0, 6.0, 1.0
                        ]
                    }
                }]
            }"#,
        );

        let helper_data = CharacterGeometricModel::extract_helper_data_for_mesh(&doc, 2);

        assert_eq!(helper_data.dummy_num, 1);
        assert_eq!(helper_data.dummy_seq.len(), 1);
        assert_eq!(
            helper_data._type & crate::character::helper::HELPER_TYPE_DUMMY,
            crate::character::helper::HELPER_TYPE_DUMMY
        );

        let dummy = &helper_data.dummy_seq[0];
        assert_eq!(dummy.id, 9);
        assert_eq!(dummy.parent_type, 1);
        assert_eq!(dummy.parent_id, 3);
        assert_eq!(
            dummy.mat_local.to_slice(),
            [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 4.0, 5.0, 6.0, 1.0]
        );
    }

    #[test]
    fn extract_helper_data_for_mesh_imports_box_helpers() {
        let doc = gltf_doc(
            r#"{
                "asset": { "version": "2.0" },
                "nodes": [{
                    "name": "Box11",
                    "matrix": [
                        1.0, 0.0, 0.0, 0.0,
                        0.0, 1.0, 0.0, 0.0,
                        0.0, 0.0, 1.0, 0.0,
                        7.0, 8.0, 9.0, 1.0
                    ],
                    "extras": {
                        "type": "box",
                        "id": 11,
                        "box_type": 2,
                        "state": 3,
                        "mesh_index": 2,
                        "center": [1.0, 2.0, 3.0],
                        "extents": [4.0, 5.0, 6.0],
                        "name_bytes": [104, 105, 116, 98, 111, 120]
                    }
                }]
            }"#,
        );

        let helper_data = CharacterGeometricModel::extract_helper_data_for_mesh(&doc, 2);

        assert_eq!(helper_data.box_num, 1);
        assert_eq!(helper_data.box_seq.len(), 1);
        assert_eq!(
            helper_data._type & crate::character::helper::HELPER_TYPE_BOX,
            crate::character::helper::HELPER_TYPE_BOX
        );

        let helper_box = &helper_data.box_seq[0];
        assert_eq!(helper_box.id, 11);
        assert_eq!(helper_box._type, 2);
        assert_eq!(helper_box.state, 3);
        assert_eq!(&helper_box.name[..6], b"hitbox");
        assert!(helper_box.name[6..].iter().all(|byte| *byte == 0));
        assert_eq!(helper_box._box.c.0.x, 1.0);
        assert_eq!(helper_box._box.c.0.y, 2.0);
        assert_eq!(helper_box._box.c.0.z, 3.0);
        assert_eq!(helper_box._box.r.0.x, 4.0);
        assert_eq!(helper_box._box.r.0.y, 5.0);
        assert_eq!(helper_box._box.r.0.z, 6.0);
    }

    #[test]
    fn extract_helper_data_for_mesh_imports_mesh_helpers() {
        let doc = gltf_doc(
            r#"{
                "asset": { "version": "2.0" },
                "nodes": [{
                    "name": "HelperMesh13",
                    "matrix": [
                        1.0, 0.0, 0.0, 0.0,
                        0.0, 1.0, 0.0, 0.0,
                        0.0, 0.0, 1.0, 0.0,
                        7.0, 8.0, 9.0, 1.0
                    ],
                    "extras": {
                        "type": "mesh",
                        "id": 13,
                        "mesh_type": 4,
                        "sub_type": 5,
                        "state": 6,
                        "mesh_index": 2,
                        "name_bytes": [109, 101, 115, 104],
                        "box_center": [1.0, 2.0, 3.0],
                        "box_extents": [4.0, 5.0, 6.0],
                        "vertices": [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
                        "faces": [{
                            "vertex": [0, 1, 2],
                            "adj_face": [4294967295, 4294967295, 4294967295],
                            "plane": [0.0, 0.0, 1.0, -2.0],
                            "center": [0.25, 0.5, 0.75]
                        }]
                    }
                }]
            }"#,
        );

        let helper_data = CharacterGeometricModel::extract_helper_data_for_mesh(&doc, 2);

        assert_eq!(helper_data.mesh_num, 1);
        assert_eq!(helper_data.mesh_seq.len(), 1);
        assert_eq!(
            helper_data._type & crate::character::helper::HELPER_TYPE_MESH,
            crate::character::helper::HELPER_TYPE_MESH
        );

        let helper_mesh = &helper_data.mesh_seq[0];
        assert_eq!(helper_mesh.id, 13);
        assert_eq!(helper_mesh._type, 4);
        assert_eq!(helper_mesh.sub_type, 5);
        assert_eq!(helper_mesh.state, 6);
        assert_eq!(&helper_mesh.name[..4], b"mesh");
        assert!(helper_mesh.name[4..].iter().all(|byte| *byte == 0));
        assert_eq!(helper_mesh.vertex_num, 3);
        assert_eq!(helper_mesh.face_num, 1);
        assert_eq!(helper_mesh.vertex_seq[1].0.x, 1.0);
        assert_eq!(helper_mesh.face_seq[0].vertex, [0, 1, 2]);
        assert_eq!(
            helper_mesh.face_seq[0].adj_face,
            [u32::MAX, u32::MAX, u32::MAX]
        );
        assert_eq!(helper_mesh.face_seq[0].plane.c, 1.0);
        assert_eq!(helper_mesh.face_seq[0].plane.d, -2.0);
        assert_eq!(helper_mesh.face_seq[0].center.0.y, 0.5);
    }
}
