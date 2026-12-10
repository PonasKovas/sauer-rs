//! `ogz-rs` is a strictly-typed parser and serializer for the Cube 2: Sauerbraten `.ogz` map format.
//! It seamlessly handles all map versions up to 33, resolving all engine quirks including the historic
//! broken GZIP trailer issue via lenient decoding.

pub mod blendmap;
pub mod data;
mod de;
mod error;
mod legacy;
pub mod pvs;
mod ser;

pub use error::OgzError;

use cube_string::CubeString;
use data::*;

/// The top-level representation of an `.ogz` map. `N` is the octree node
/// type, [`OctreeNode`] unless parsed with [`OgzMap::parse_with`].
#[derive(Debug, Clone, PartialEq, PartialOrd)]
pub struct OgzMap<N = OctreeNode> {
    pub version: i32,
    pub world_size: i32,
    /// Map vars (`VARR` and friends). Old maps' header fields become vars too,
    /// as the engine sets them on load.
    pub variables: Vec<Variable>,

    // Game Extras
    pub game_type: Option<CubeString>,
    pub eif: u16, // Extra entity info size
    pub extra_game_data: Vec<u8>,

    pub mru_textures: Vec<u16>,
    pub entities: Vec<Entity>,
    pub vslots: Vec<Option<VSlot>>,
    pub octree: N,

    pub lightmaps: Vec<Lightmap>,
    pub pvs: Option<pvs::Pvs>,

    /// The blendmap quadtree, if the map has one.
    pub blendmap: Option<blendmap::BlendNode>,
}

impl OgzMap {
    /// Deserializes a map from a raw byte slice (the contents of the `.ogz` file).
    pub fn parse(data: &[u8]) -> Result<Self, crate::error::OgzError> {
        Self::parse_with(data, OctreeNode::from)
    }

    /// Serializes the map to the modern Version 33 `.ogz` byte array using default compression.
    pub fn serialize(&self) -> Result<Vec<u8>, crate::error::OgzError> {
        crate::ser::serialize_map(self, flate2::Compression::default())
    }

    /// Serializes the map using a specific compression level.
    pub fn serialize_with(
        &self,
        compression: flate2::Compression,
    ) -> Result<Vec<u8>, crate::error::OgzError> {
        crate::ser::serialize_map(self, compression)
    }
}

impl<N> OgzMap<N> {
    /// Deserializes a map, building the octree with `build`. It gets each cube
    /// once its children are built, so the full [`OctreeNode`] tree, with all
    /// its surface data, never exists unless `build` keeps it.
    pub fn parse_with(
        data: &[u8],
        build: impl FnMut(ParsedCube<N>) -> N,
    ) -> Result<Self, crate::error::OgzError> {
        crate::de::parse_map(data, build)
    }
}
