use cube_string::CubeString;

pub use sauer_core::{
    Clip, Entity, EntityType, ItemType, Material, VSlot, VSlotParam, VSlotProps, Volume,
};

#[derive(Debug, Clone, PartialEq, PartialOrd)]
pub enum Variable {
    Int { name: CubeString, value: i32 },
    Float { name: CubeString, value: f32 },
    String { name: CubeString, value: CubeString },
}

#[derive(Debug, Clone, PartialEq, PartialOrd)]
pub enum OctreeNode {
    Children(Box<[OctreeNode; 8]>),
    Empty(CubeInfo),
    Solid(CubeInfo),
    Normal {
        info: CubeInfo,
        edges: [u8; 12],
    },
    LodCube {
        info: CubeInfo,
        children: Box<[OctreeNode; 8]>,
    },
}

/// One cube as the parser reads it, its children already built into `N`.
/// [`OgzMap::parse_with`](crate::OgzMap::parse_with) hands every cube to the
/// caller, who keeps only what it needs.
#[derive(Debug)]
pub enum ParsedCube<N> {
    Children(Box<[N; 8]>),
    Empty(CubeInfo),
    Solid(CubeInfo),
    Normal {
        info: CubeInfo,
        edges: [u8; 12],
    },
    LodCube {
        info: CubeInfo,
        children: Box<[N; 8]>,
    },
}

impl From<ParsedCube<OctreeNode>> for OctreeNode {
    fn from(cube: ParsedCube<OctreeNode>) -> Self {
        match cube {
            ParsedCube::Children(children) => Self::Children(children),
            ParsedCube::Empty(info) => Self::Empty(info),
            ParsedCube::Solid(info) => Self::Solid(info),
            ParsedCube::Normal { info, edges } => Self::Normal { info, edges },
            ParsedCube::LodCube { info, children } => Self::LodCube { info, children },
        }
    }
}

#[derive(Debug, Clone, PartialEq, PartialOrd)]
pub struct CubeInfo {
    pub textures: [u16; 6],
    pub surfaces: Surfaces,
}

#[derive(Debug, Clone, PartialEq, PartialOrd)]
pub enum Surfaces {
    None,
    Legacy(Box<LegacySurfaceData>),
    Modern(ModernSurfaceData),
}

impl Surfaces {
    pub fn material(&self) -> Option<Material> {
        match self {
            Self::Modern(m) => m.material,
            Self::Legacy(l) => l.material,
            Self::None => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, PartialOrd)]
pub struct LegacySurfaceData {
    pub material: Option<Material>,
    /// Per face, in today's face order.
    pub faces: [Option<LegacyFace>; 6],
    /// Which faces are merged (bits 0-5), from v20.
    pub merged: Option<u8>,
    /// The merged rectangle of each face that has one.
    pub merges: [Option<LegacyMerge>; 6],
}

#[derive(Debug, Clone, PartialEq, PartialOrd)]
pub struct LegacyFace {
    pub surface: LegacySurface,
    /// One per corner, each axis as 0-255 for -1 to 1.
    pub normals: Option<[[u8; 3]; 4]>,
    /// The second layer, when `surface.layer` has the blend bit (2).
    pub blend: Option<LegacySurface>,
}

/// The engine's `surfacecompat`: where a face is in its lightmap.
#[derive(Debug, Clone, PartialEq, PartialOrd)]
pub struct LegacySurface {
    pub texcoords: [u8; 8],
    pub w: u8,
    pub h: u8,
    pub x: u16,
    pub y: u16,
    pub lmid: u8,
    pub layer: u8,
}

/// The engine's `mergecompat`.
#[derive(Debug, Clone, PartialEq, PartialOrd)]
pub struct LegacyMerge {
    pub u1: u16,
    pub u2: u16,
    pub v1: u16,
    pub v2: u16,
}

#[derive(Debug, Clone, PartialEq, PartialOrd)]
pub struct ModernSurfaceData {
    pub material: Option<Material>,
    pub merged: Option<u8>,
    pub surfaces: Option<ModernSurfaces>,
}

#[derive(Debug, Clone, PartialEq, PartialOrd)]
pub struct ModernSurfaces {
    pub surfmask: u8,
    pub totalverts: u8,
    pub faces: Vec<ModernFace>,
}

#[derive(Debug, Clone, PartialEq, PartialOrd)]
pub struct ModernFace {
    pub lmid: [u8; 2],
    pub vertmask: u8,
    pub numverts: u8,
    pub xyz: Option<[u16; 4]>,
    pub uv: Option<[u16; 4]>,
    pub dup_uv: Option<[u16; 4]>,
    pub norm: Option<u16>,
    pub verts: Vec<ModernVert>,
    pub dup_verts: Vec<ModernDupVert>,
}

#[derive(Debug, Clone, PartialEq, PartialOrd)]
pub struct ModernVert {
    pub xyz: Option<[u16; 2]>,
    pub uv: Option<[u16; 2]>,
    pub norm: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, PartialOrd)]
pub struct ModernDupVert {
    pub uv: Option<[u16; 2]>,
}

#[derive(Debug, Clone, PartialEq, PartialOrd)]
pub struct Lightmap {
    pub map_type: u8,
    pub unlit: Option<(u16, u16)>,
    pub data: Vec<u8>,
}
