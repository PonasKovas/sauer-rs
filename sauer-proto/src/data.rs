use crate::error::EnumConvertResultExt;
use crate::internal::{
    constants::{DMF, DNF},
    macros::{make_enum, make_struct},
    primitives::{read_varint_float, write_varint_float},
};
use cube_string::CubeString;
use num_enum::{FromPrimitive, IntoPrimitive, TryFromPrimitive};

mod base_info;
mod base_spawn;
mod clipboard;
mod cn;
mod direction;
mod edit_var_value;
mod flag_state;
pub(crate) mod tex_ref;
pub(crate) mod vec3;
mod vslot;

pub use base_info::BaseInfo;
pub use base_spawn::BaseSpawn;
pub use clipboard::{ClipboardPayload, MAX_CLIENT_UNPACK_LEN, UndoEntity, UndoPayload, VSlotData};
pub use cn::Cn;
pub use direction::Direction;
pub use edit_var_value::EditVarValue;
pub use flag_state::{FlagLocation, FlagState, FlagStateHoldTeam, InitFlags};
pub use tex_ref::TexRef;

pub use sauer_core::{
    EntityType, ItemType, Orient, Selection as SelInfo, VSlotParam, VSlotProps, Vec3,
};

impl crate::internal::SauerWrite for Orient {
    fn sauer_write(&self, out: &mut Vec<u8>) {
        (*self as i32).sauer_write(out);
    }
}
impl crate::internal::SauerRead for Orient {
    fn sauer_read(reader: &mut &[u8]) -> Result<Self, crate::ParseError> {
        Orient::try_from(i32::sauer_read(reader)?).in_enum("Orient")
    }
}
impl crate::internal::SauerWrite for EntityType {
    fn sauer_write(&self, out: &mut Vec<u8>) {
        (i32::from(*self)).sauer_write(out);
    }
}
impl crate::internal::SauerRead for EntityType {
    fn sauer_read(reader: &mut &[u8]) -> Result<Self, crate::ParseError> {
        // Unknown types land in `GameSpecific`.
        Ok(EntityType::from(i32::sauer_read(reader)?))
    }
}
impl crate::internal::SauerWrite for ItemType {
    fn sauer_write(&self, out: &mut Vec<u8>) {
        (*self as i32).sauer_write(out);
    }
}
impl crate::internal::SauerRead for ItemType {
    fn sauer_read(reader: &mut &[u8]) -> Result<Self, crate::ParseError> {
        ItemType::try_from(i32::sauer_read(reader)?).in_enum("ItemType")
    }
}
/// A base's ammo type: 0 means it holds none.
impl crate::internal::SauerWrite for Option<ItemType> {
    fn sauer_write(&self, out: &mut Vec<u8>) {
        self.map_or(0, |t| t as i32).sauer_write(out);
    }
}
impl crate::internal::SauerRead for Option<ItemType> {
    fn sauer_read(reader: &mut &[u8]) -> Result<Self, crate::ParseError> {
        match i32::sauer_read(reader)? {
            0 => Ok(None),
            v => ItemType::try_from(v).in_enum("ItemType").map(Some),
        }
    }
}

impl crate::internal::SauerWrite for SelInfo {
    fn sauer_write(&self, out: &mut Vec<u8>) {
        self.o.sauer_write(out);
        self.s.sauer_write(out);
        self.grid.sauer_write(out);
        self.orient.sauer_write(out);
        self.cx.sauer_write(out);
        self.cxs.sauer_write(out);
        self.cy.sauer_write(out);
        self.cys.sauer_write(out);
        self.corner.sauer_write(out);
    }
}
impl crate::internal::SauerRead for SelInfo {
    fn sauer_read(reader: &mut &[u8]) -> Result<Self, crate::ParseError> {
        Ok(SelInfo {
            o: crate::internal::SauerRead::sauer_read(reader)?,
            s: crate::internal::SauerRead::sauer_read(reader)?,
            grid: crate::internal::SauerRead::sauer_read(reader)?,
            orient: crate::internal::SauerRead::sauer_read(reader)?,
            cx: crate::internal::SauerRead::sauer_read(reader)?,
            cxs: crate::internal::SauerRead::sauer_read(reader)?,
            cy: crate::internal::SauerRead::sauer_read(reader)?,
            cys: crate::internal::SauerRead::sauer_read(reader)?,
            corner: crate::internal::SauerRead::sauer_read(reader)?,
        })
    }
}

make_enum!([i32] SetTeamReason {
    /// Not announced (the engine uses it for spectators and the welcome).
    Silent = -1, Switched = 0, Forced = 1,
});

make_enum!([i32] Gun {
    Fist = 0, Sg = 1, Cg = 2, Rl = 3, Rifle = 4, Gl = 5, Pistol = 6,
});

make_enum!([i32] MasterMode {
    Open = 0, Veto = 1, Locked = 2, Private = 3, Password = 4, Auth = 5,
});

/// A player's model. The engine sends any int here: the vanilla server gives
/// bots `rnd(128)` and clients send whatever they like. Clients draw an unknown
/// model as their own one, and bots as `model % 5`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, FromPrimitive, IntoPrimitive,
)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[repr(i32)]
pub enum PlayerModel {
    MrFixit = 0,
    Snoutx10k = 1,
    Ogro2 = 2,
    Inky = 3,
    CaptainCannon = 4,
    #[num_enum(catch_all)]
    Other(i32),
}
impl crate::internal::SauerWrite for PlayerModel {
    fn sauer_write(&self, out: &mut Vec<u8>) {
        i32::from(*self).sauer_write(out);
    }
}
impl crate::internal::SauerRead for PlayerModel {
    fn sauer_read(reader: &mut &[u8]) -> Result<Self, crate::ParseError> {
        Ok(PlayerModel::from(i32::sauer_read(reader)?))
    }
}
#[cfg(feature = "lua")]
const _: () = {
    use mlua::{FromLua, IntoLua, Lua, Value};

    impl IntoLua for PlayerModel {
        fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
            let s = match self {
                PlayerModel::MrFixit => "MrFixit",
                PlayerModel::Snoutx10k => "Snoutx10k",
                PlayerModel::Ogro2 => "Ogro2",
                PlayerModel::Inky => "Inky",
                PlayerModel::CaptainCannon => "CaptainCannon",
                PlayerModel::Other(n) => return n.into_lua(lua),
            };
            Ok(Value::String(lua.create_string(s.as_bytes())?))
        }
    }

    impl FromLua for PlayerModel {
        fn from_lua(value: Value, lua: &Lua) -> mlua::Result<Self> {
            if let Value::Integer(i) = value {
                let i = i32::try_from(i).map_err(mlua::Error::external)?;
                return Ok(PlayerModel::from(i));
            }
            let s = String::from_lua(value, lua)?;
            match s.as_str() {
                "MrFixit" => Ok(PlayerModel::MrFixit),
                "Snoutx10k" => Ok(PlayerModel::Snoutx10k),
                "Ogro2" => Ok(PlayerModel::Ogro2),
                "Inky" => Ok(PlayerModel::Inky),
                "CaptainCannon" => Ok(PlayerModel::CaptainCannon),
                _ => Err(mlua::Error::FromLuaConversionError {
                    from: "string",
                    to: "PlayerModel".to_owned(),
                    message: Some(format!("unknown variant '{s}' for PlayerModel")),
                }),
            }
        }
    }
};

make_enum!(
    /// Game mode identifier, including local-only modes (negative values).
    [i32] GameMode {
    Sp = -3, Dmsp = -2, Demo = -1, Ffa = 0, CoopEdit = 1, TeamPlay = 2,
    Instagib = 3, InstaTeam = 4, Efficiency = 5, EfficTeam = 6,
    Tactics = 7, TacTeam = 8, Capture = 9, RegenCapture = 10, Ctf = 11,
    InstaCTF = 12, Protect = 13, InstaProtect = 14, Hold = 15,
    InstaHold = 16, EfficCTF = 17, EfficProtect = 18, EfficHold = 19,
    Collect = 20, InstaCollect = 21, EfficCollect = 22,
});

impl GameMode {
    pub fn has_teams(&self) -> bool {
        ![
            Self::Ffa,
            Self::CoopEdit,
            Self::Instagib,
            Self::Efficiency,
            Self::Tactics,
        ]
        .contains(self)
    }
    pub fn is_insta(&self) -> bool {
        [
            Self::Instagib,
            Self::InstaTeam,
            Self::InstaCTF,
            Self::InstaProtect,
            Self::InstaHold,
            Self::InstaCollect,
        ]
        .contains(self)
    }
    /// The engine's `m_hold`: hold the flag, in any of its variants.
    pub fn is_hold(&self) -> bool {
        [Self::Hold, Self::InstaHold, Self::EfficHold].contains(self)
    }
}

make_enum!(
/// Server-side AI bot type.
[i32] AiType {
    None = 0, Bot = 1,
});

make_enum!(
/// Player armour type, determining damage reduction percentage.
[i32] ArmourType {
    /// Blue armour: 20% damage reduction.
    Blue = 0,
    /// Green armour: 40% damage reduction.
    Green = 1,
    /// Yellow armour: 60% damage reduction.
    Yellow = 2,
});

make_enum!(
/// Physical movement/contact state of an entity.
#[derive(Default)]
[u8] PhysState {
    #[default] Float = 0, Fall = 1, Slide = 2, Slope = 3, Floor = 4,
    StepUp = 5, StepDown = 6, Bounce = 7,
});

make_enum!(
/// Edit face operation mode.
[i32] EditFaceMode {
    /// Push or pull cube edges.
    Default = 0,
    /// Fill the selected region.
    Fill = 1,
    /// Corner edit mode.
    Corner = 2,
});

make_enum!([i32] ClientState {
    Alive = 0, Dead = 1, Spawning = 2, Lagged = 3, Editing = 4, Spectator = 5,
});

make_enum!([i32] Privilege {
    None = 0, Master = 1, Auth = 2, Admin = 3,
});

// No make_enum! macro for these two because they have some special retarded format on the wire

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, TryFromPrimitive)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[repr(i8)]
pub enum Movement {
    Back = -1,
    None = 0,
    Forward = 1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, TryFromPrimitive)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[repr(i8)]
pub enum Strafe {
    Left = -1,
    None = 0,
    Right = 1,
}

#[cfg(feature = "lua")]
const _: () = {
    use mlua::{FromLua, IntoLua, Lua, Value};

    impl IntoLua for Movement {
        fn into_lua(self, lua: &Lua) -> Result<Value, mlua::Error> {
            let s = match self {
                Movement::Back => "Back",
                Movement::None => "None",
                Movement::Forward => "Forward",
            };

            Ok(Value::String(lua.create_string(s.as_bytes())?))
        }
    }
    impl FromLua for Movement {
        fn from_lua(value: Value, lua: &Lua) -> mlua::Result<Self> {
            let s = String::from_lua(value, lua)?;
            match s.as_str() {
                "Back" => Ok(Movement::Back),
                "None" => Ok(Movement::None),
                "Forward" => Ok(Movement::Forward),
                _ => Err(mlua::Error::FromLuaConversionError {
                    from: "string",
                    to: "Movement".to_owned(),
                    message: Some(format!("unknown variant '{}' for Movement", s)),
                }),
            }
        }
    }

    impl IntoLua for Strafe {
        fn into_lua(self, lua: &Lua) -> Result<Value, mlua::Error> {
            let s = match self {
                Strafe::Left => "Left",
                Strafe::None => "None",
                Strafe::Right => "Right",
            };

            Ok(Value::String(lua.create_string(s.as_bytes())?))
        }
    }
    impl FromLua for Strafe {
        fn from_lua(value: Value, lua: &Lua) -> mlua::Result<Self> {
            let s = String::from_lua(value, lua)?;
            match s.as_str() {
                "Left" => Ok(Strafe::Left),
                "None" => Ok(Strafe::None),
                "Right" => Ok(Strafe::Right),
                _ => Err(mlua::Error::FromLuaConversionError {
                    from: "string",
                    to: "Strafe".to_owned(),
                    message: Some(format!("unknown variant '{}' for Strafe", s)),
                }),
            }
        }
    }
};

make_struct!(
/// State for a client resuming a game (e.g., late join).
ClientResumeState {
    client_num: Cn,
    state: ClientState,
    frags: i32,
    flags: i32,
    deaths: i32,
    quad_millis: i32,
    player_state: PlayerState,
});

make_struct!(ClientTokenState {
    client_num: Cn,
    tokens: i32,
});

make_struct!(DroppedToken {
    id: i32,
    team: i32,
    yaw: i32,
});

make_struct!(
/// Information to represent a spawned item in the world.
ItemSpawn {
    item_index: i32,
    item_type: ItemType,
});

make_struct!(
/// Represents a master/admin client configuration broadcast to everyone.
MasterClient {
    client_num: Cn,
    privilege: Privilege,
});

make_struct!(
/// Ammo counts for each weapon slot.
PlayerAmmo {
    shotgun: i32,
    chaingun: i32,
    rocket_launcher: i32,
    rifle: i32,
    grenade_launcher: i32,
    pistol: i32,
});

impl PlayerAmmo {
    /// The ammo of `gun`, or `None` for the fist.
    pub fn of(&self, gun: Gun) -> Option<i32> {
        self.clone().of_mut(gun).copied()
    }

    /// The ammo of `gun`, or `None` for the fist, which needs none.
    pub fn of_mut(&mut self, gun: Gun) -> Option<&mut i32> {
        Some(match gun {
            Gun::Fist => return None,
            Gun::Sg => &mut self.shotgun,
            Gun::Cg => &mut self.chaingun,
            Gun::Rl => &mut self.rocket_launcher,
            Gun::Rifle => &mut self.rifle,
            Gun::Gl => &mut self.grenade_launcher,
            Gun::Pistol => &mut self.pistol,
        })
    }
}

make_struct!(
/// Represents the game state of a player/client.
PlayerState {
    life_sequence: i32,
    health: i32,
    max_health: i32,
    armour: i32,
    armour_type: ArmourType,
    gun_select: Gun,
    ammo: PlayerAmmo,
});

make_struct!(
/// Contains ray/hit information from a weapon shot or explosion.
HitInfo {
    target_cn: Cn,
    life_sequence: i32,
    dist: f32 => write_varint_float::<DMF>, read_varint_float::<DMF>,
    rays: i32,
    dir: Vec3<f32> => vec3::write_quantized::<DNF>, vec3::read_quantized::<DNF>,
});

make_struct!(StolenToken { id: i32, yaw: i32 });

make_struct!(
/// Stores the number of frags a particular team has.
TeamInfo {
    team: CubeString,
    frags: i32,
});

make_struct!(TokenBaseSpawn {
    team: i32,
    pos: Vec3<f32> => vec3::write_quantized::<DMF>, vec3::read_quantized::<DMF>,
});

make_struct!(TokenState {
    id: i32,
    team: i32,
    yaw: i32,
    pos: Vec3<f32> => vec3::write_quantized::<DMF>, vec3::read_quantized::<DMF>,
});

make_struct!(FlagSpawn {
    team: i32,
    pos: Vec3<f32> => vec3::write_quantized::<DMF>, vec3::read_quantized::<DMF>,
});
