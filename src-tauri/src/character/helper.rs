use binrw::{binwrite, BinWrite};
use serde::Serialize;

use crate::math::{LwBox, LwMatrix44, LwPlane, LwSphere, LwVector3};

fn serialize_fixed_cstr<const N: usize, S: serde::Serializer>(
    buf: &[u8; N],
    ser: S,
) -> Result<S::Ok, S::Error> {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(N);
    let s = String::from_utf8_lossy(&buf[..end]);
    ser.serialize_str(&s)
}

pub const HELPER_TYPE_DUMMY: u32 = 0x0001;
pub const HELPER_TYPE_BOX: u32 = 0x0002;
pub const HELPER_TYPE_MESH: u32 = 0x0004;
pub const HELPER_TYPE_BBOX: u32 = 0x0010;
pub const HELPER_TYPE_BSPHERE: u32 = 0x0020;

#[derive(Debug, Serialize, BinWrite)]
pub struct HelperDummyInfo {
    pub id: u32,
    pub mat: LwMatrix44,
    pub mat_local: LwMatrix44,
    // 0: default, 1: bone parent, 2: bone dummy parent
    pub parent_type: u32,
    pub parent_id: u32,
}

#[derive(Debug, Serialize, BinWrite)]
pub struct HelperBoxInfo {
    pub id: u32,
    pub _type: u32,
    pub state: u32,
    pub _box: LwBox,
    pub mat: LwMatrix44,
    #[serde(serialize_with = "serialize_fixed_cstr::<32, _>")]
    pub name: [u8; 32],
}

#[derive(Debug, Serialize, BinWrite)]
pub struct HelperMeshFaceInfo {
    pub vertex: [u32; 3],
    pub adj_face: [u32; 3],

    pub plane: LwPlane,
    pub center: LwVector3,
}

#[derive(Debug, Serialize, BinWrite)]
pub struct HelperMeshInfo {
    pub id: u32,
    pub _type: u32,
    pub sub_type: u32,

    #[serde(serialize_with = "serialize_fixed_cstr::<32, _>")]
    pub name: [u8; 32],
    pub state: u32,
    pub mat: LwMatrix44,
    pub _box: LwBox,

    pub vertex_num: u32,
    pub face_num: u32,

    pub vertex_seq: Vec<LwVector3>,

    pub face_seq: Vec<HelperMeshFaceInfo>,
}

#[derive(Debug, Serialize, BinWrite)]
pub struct BoundingBoxInfo {
    pub id: u32,
    pub _box: LwBox,
    pub mat: LwMatrix44,
}

#[derive(Debug, Serialize, BinWrite)]
pub struct BoundingSphereInfo {
    pub id: u32,
    pub sphere: LwSphere,
    pub mat: LwMatrix44,
}

#[binwrite]
#[derive(Debug, Serialize)]
pub struct HelperData {
    pub _type: u32,

    #[bw(if(_type & HELPER_TYPE_DUMMY > 0))]
    pub dummy_num: u32,

    #[bw(if(*dummy_num > 0))]
    pub dummy_seq: Vec<HelperDummyInfo>,

    #[bw(if(_type &  HELPER_TYPE_BOX > 0))]
    pub box_num: u32,

    #[bw(if(*box_num > 0))]
    pub box_seq: Vec<HelperBoxInfo>,

    #[bw(if(_type & HELPER_TYPE_MESH > 0))]
    pub mesh_num: u32,

    #[bw(if(*mesh_num > 0))]
    pub mesh_seq: Vec<HelperMeshInfo>,

    #[bw(if(_type & HELPER_TYPE_BBOX > 0))]
    pub bbox_num: u32,

    #[bw(if(*bbox_num > 0))]
    pub bbox_seq: Vec<BoundingBoxInfo>,

    #[bw(if(_type & HELPER_TYPE_BSPHERE > 0))]
    pub bsphere_num: u32,

    #[bw(if(*bsphere_num > 0))]
    pub bsphere_seq: Vec<BoundingSphereInfo>,
}

impl HelperData {
    pub fn get_size(&self) -> u32 {
        let mut size = std::mem::size_of::<u32>();

        if self._type & HELPER_TYPE_DUMMY > 0 {
            size += std::mem::size_of::<u32>();
            if self.dummy_num > 0 {
                size += self.dummy_seq.len()
                    * (std::mem::size_of::<u32>()
                        + std::mem::size_of::<LwMatrix44>() * 2
                        + std::mem::size_of::<u32>() * 2);
            }
        }

        if self._type & HELPER_TYPE_BOX > 0 {
            size += std::mem::size_of::<u32>();
            if self.box_num > 0 {
                size += self.box_seq.len()
                    * (std::mem::size_of::<u32>() * 3
                        + std::mem::size_of::<LwBox>()
                        + std::mem::size_of::<LwMatrix44>()
                        + 32);
            }
        }

        if self._type & HELPER_TYPE_MESH > 0 {
            size += std::mem::size_of::<u32>();
            if self.mesh_num > 0 {
                for mesh in &self.mesh_seq {
                    size += std::mem::size_of::<u32>() * 3
                        + 32
                        + std::mem::size_of::<u32>()
                        + std::mem::size_of::<LwMatrix44>()
                        + std::mem::size_of::<LwBox>()
                        + std::mem::size_of::<u32>() * 2;
                    size += mesh.vertex_seq.len() * std::mem::size_of::<LwVector3>();
                    size += mesh.face_seq.len()
                        * (std::mem::size_of::<u32>() * 6
                            + std::mem::size_of::<LwPlane>()
                            + std::mem::size_of::<LwVector3>());
                }
            }
        }

        if self._type & HELPER_TYPE_BBOX > 0 {
            size += std::mem::size_of::<u32>();
            if self.bbox_num > 0 {
                size += self.bbox_seq.len()
                    * (std::mem::size_of::<u32>()
                        + std::mem::size_of::<LwBox>()
                        + std::mem::size_of::<LwMatrix44>());
            }
        }

        if self._type & HELPER_TYPE_BSPHERE > 0 {
            size += std::mem::size_of::<u32>();
            if self.bsphere_num > 0 {
                size += self.bsphere_seq.len()
                    * (std::mem::size_of::<u32>()
                        + std::mem::size_of::<LwSphere>()
                        + std::mem::size_of::<LwMatrix44>());
            }
        }

        size as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use binrw::BinWrite;
    use cgmath::{Matrix4, SquareMatrix, Vector3};
    use std::io::Cursor;

    fn identity() -> LwMatrix44 {
        LwMatrix44(Matrix4::identity())
    }

    #[test]
    fn helper_data_size_matches_serialized_payload_for_all_helper_types() {
        let mut box_name = [0u8; 32];
        box_name[..6].copy_from_slice(b"hitbox");

        let mut mesh_name = [0u8; 32];
        mesh_name[..4].copy_from_slice(b"mesh");

        let helper_data = HelperData {
            _type: HELPER_TYPE_DUMMY
                | HELPER_TYPE_BOX
                | HELPER_TYPE_MESH
                | HELPER_TYPE_BBOX
                | HELPER_TYPE_BSPHERE,
            dummy_num: 1,
            dummy_seq: vec![HelperDummyInfo {
                id: 1,
                mat: identity(),
                mat_local: identity(),
                parent_type: 2,
                parent_id: 3,
            }],
            box_num: 1,
            box_seq: vec![HelperBoxInfo {
                id: 4,
                _type: 5,
                state: 6,
                _box: LwBox {
                    c: LwVector3(Vector3::new(1.0, 2.0, 3.0)),
                    r: LwVector3(Vector3::new(4.0, 5.0, 6.0)),
                },
                mat: identity(),
                name: box_name,
            }],
            mesh_num: 1,
            mesh_seq: vec![HelperMeshInfo {
                id: 7,
                _type: 8,
                sub_type: 9,
                name: mesh_name,
                state: 10,
                mat: identity(),
                _box: LwBox {
                    c: LwVector3(Vector3::new(7.0, 8.0, 9.0)),
                    r: LwVector3(Vector3::new(10.0, 11.0, 12.0)),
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
            bbox_num: 1,
            bbox_seq: vec![BoundingBoxInfo {
                id: 11,
                _box: LwBox {
                    c: LwVector3(Vector3::new(13.0, 14.0, 15.0)),
                    r: LwVector3(Vector3::new(16.0, 17.0, 18.0)),
                },
                mat: identity(),
            }],
            bsphere_num: 1,
            bsphere_seq: vec![BoundingSphereInfo {
                id: 12,
                sphere: LwSphere {
                    c: LwVector3(Vector3::new(19.0, 20.0, 21.0)),
                    r: 22.0,
                },
                mat: identity(),
            }],
        };

        let mut cursor = Cursor::new(Vec::new());
        helper_data
            .write_le(&mut cursor)
            .expect("serialize helper payload");

        assert_eq!(helper_data.get_size() as usize, cursor.into_inner().len());
    }
}
