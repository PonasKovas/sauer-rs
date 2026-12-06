//! Server Query protocol (Server Info & ExtInfo)
//!
//! This is separate from the rest of the protocol and operates simply by sending messages to the UDP socket which is usually
//! on port `NORMAL_PORT+1`.
//!
//! Every reply starts with the request it answers, byte for byte. A server
//! should answer with [`ServerQueryResponse::to_reply`] so that echo is exact;
//! [`ServerQueryResponse::to_bytes`] rebuilds it from the response's fields.

use crate::{
    ParseError,
    data::{ClientState, Gun, Privilege},
    internal::{SauerRead, SauerWrite},
};
use constants::*;
use cube_string::CubeString;

pub mod constants;

/// The engine ignores longer requests (`MAXPINGDATA`).
pub const MAX_REQUEST_LEN: usize = 32;

#[derive(Debug, Clone, PartialEq)]
pub enum ServerQueryRequest {
    ServerInfo { ping_id: i32 },
    ExtInfo(ExtInfoRequest),
}

impl ServerQueryRequest {
    pub fn parse(buf: &[u8]) -> Result<Self, ParseError> {
        if buf.len() > MAX_REQUEST_LEN {
            return Err(ParseError::ServerQueryTooLong(buf.len()));
        }
        let mut r = buf;
        if r.is_empty() {
            return Err(ParseError::UnexpectedEof { expected: 1 });
        }
        let ping_id = i32::sauer_read(&mut r)?;
        if ping_id == 0 && !r.is_empty() {
            Ok(Self::ExtInfo(ExtInfoRequest::from_reader(&mut r)?))
        } else {
            Ok(Self::ServerInfo { ping_id })
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut w = Vec::new();
        match self {
            Self::ServerInfo { ping_id } => ping_id.sauer_write(&mut w),
            Self::ExtInfo(ext_req) => {
                0i32.sauer_write(&mut w);
                ext_req.write_to(&mut w);
            }
        }
        w
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ServerQueryResponse {
    ServerInfo {
        ping_id: i32,
        num_clients: i32,
        protocol_version: i32,
        game_mode: i32,
        remaining_time: i32,
        max_clients: i32,
        master_mode: i32,
        is_paused: bool,
        game_speed: i32,
        map_name: CubeString,
        server_desc: CubeString,
    },
    ExtInfo(ExtInfoResponse),
}

impl ServerQueryResponse {
    /// The request this answers, as a standard client sends it.
    pub fn request(&self) -> ServerQueryRequest {
        match self {
            Self::ServerInfo { ping_id, .. } => {
                ServerQueryRequest::ServerInfo { ping_id: *ping_id }
            }
            Self::ExtInfo(ext_resp) => ServerQueryRequest::ExtInfo(ext_resp.request()),
        }
    }

    /// The reply with the echo rebuilt from [`Self::request`].
    pub fn to_bytes(&self) -> Vec<u8> {
        self.to_reply(&self.request().to_bytes())
    }

    /// The reply to the raw `request` bytes, which go back untouched like the
    /// engine does.
    pub fn to_reply(&self, request: &[u8]) -> Vec<u8> {
        let mut w = request.to_vec();
        match self {
            Self::ServerInfo {
                ping_id: _,
                num_clients,
                protocol_version,
                game_mode,
                remaining_time,
                max_clients,
                master_mode,
                is_paused,
                game_speed,
                map_name,
                server_desc,
            } => {
                num_clients.sauer_write(&mut w);

                let attrs = if *is_paused || *game_speed != 100 {
                    7
                } else {
                    5
                };
                attrs.sauer_write(&mut w);

                protocol_version.sauer_write(&mut w);
                game_mode.sauer_write(&mut w);
                remaining_time.sauer_write(&mut w);
                max_clients.sauer_write(&mut w);
                master_mode.sauer_write(&mut w);

                if attrs == 7 {
                    (if *is_paused { 1i32 } else { 0i32 }).sauer_write(&mut w);
                    game_speed.sauer_write(&mut w);
                }

                map_name.sauer_write(&mut w);
                server_desc.sauer_write(&mut w);
            }
            Self::ExtInfo(ext_resp) => ext_resp.write_to(&mut w),
        }
        w
    }

    /// Parses a reply. A first int of 0 means ExtInfo, so a server info ping
    /// should use a nonzero `ping_id`.
    pub fn from_bytes(buf: &[u8]) -> Result<Self, ParseError> {
        let mut r = buf;
        let ping_id = i32::sauer_read(&mut r)?;
        if ping_id == 0 {
            return Ok(Self::ExtInfo(ExtInfoResponse::from_bytes(buf)?));
        }

        let num_clients = i32::sauer_read(&mut r)?;
        // Like the engine's server browser: any number of attributes. The
        // first five are always there, pause and speed only when one is set.
        let num_attrs = i32::sauer_read(&mut r)?;
        if num_attrs < 5 {
            return Err(ParseError::InvalidServerInfo(num_attrs));
        }
        let attrs = (0..num_attrs)
            .map(|_| i32::sauer_read(&mut r))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self::ServerInfo {
            ping_id,
            num_clients,
            protocol_version: attrs[0],
            game_mode: attrs[1],
            remaining_time: attrs[2],
            max_clients: attrs[3],
            master_mode: attrs[4],
            is_paused: attrs.get(5).is_some_and(|&p| p != 0),
            game_speed: attrs.get(6).copied().unwrap_or(100),
            map_name: CubeString::sauer_read(&mut r)?,
            server_desc: CubeString::sauer_read(&mut r)?,
        })
    }
}

/// ExtInfo requests that the client may send to a server
#[derive(Debug, Clone, PartialEq)]
pub enum ExtInfoRequest {
    /// Requests the server's uptime in seconds
    Uptime,
    /// Requests the stats for all or a specific player
    PlayerStats { client_number: Option<i32> },
    /// Requests the team scores
    TeamScore,
    /// A command the server doesn't know. The engine answers it with
    /// [`ExtInfoResponse::UnknownCommand`].
    Unknown { command: i32 },
}

impl ExtInfoRequest {
    pub(crate) fn from_reader(r: &mut &[u8]) -> Result<Self, ParseError> {
        let msg_type = i32::sauer_read(r)?;

        Ok(match msg_type {
            EXT_UPTIME => Self::Uptime,
            EXT_PLAYERSTATS => {
                let cn = i32::sauer_read(r)?;
                Self::PlayerStats {
                    client_number: if cn < 0 { None } else { Some(cn) },
                }
            }
            EXT_TEAMSCORE => Self::TeamScore,
            command => Self::Unknown { command },
        })
    }

    pub(crate) fn write_to(&self, w: &mut Vec<u8>) {
        match self {
            Self::Uptime => EXT_UPTIME.sauer_write(w),
            Self::PlayerStats { client_number } => {
                EXT_PLAYERSTATS.sauer_write(w);
                client_number.unwrap_or(-1).sauer_write(w);
            }
            Self::TeamScore => EXT_TEAMSCORE.sauer_write(w),
            Self::Unknown { command } => command.sauer_write(w),
        }
    }
}

/// ExtInfo responses from the server (engine `fpsgame/extinfo.h`).
#[derive(Debug, Clone, PartialEq)]
pub enum ExtInfoResponse {
    Uptime {
        seconds: i32,
    },
    /// One packet of a player stats reply. Every packet repeats the header
    /// (the requested cn, or `None` for all players), and a reply is the ids
    /// packet followed by one stats packet per player, or a lone error.
    PlayerStats {
        client_number: Option<i32>,
        body: PlayerStatsBody,
    },
    TeamScore {
        game_mode: i32,
        remaining_time: i32,
        /// `None` when the mode has no teams.
        scores: Option<Vec<ScoreData>>,
    },
    /// The answer to an [`ExtInfoRequest::Unknown`].
    UnknownCommand {
        command: i32,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum PlayerStatsBody {
    /// The requested cn isn't on the server.
    Error,
    Ids(Vec<i32>),
    Stats(PlayerStats),
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlayerStats {
    pub client_num: i32,
    pub ping: i32,
    pub name: CubeString,
    pub team: CubeString,
    pub frags: i32,
    pub flags: i32,
    pub deaths: i32,
    pub teamkills: i32,
    /// Accuracy in percent (damage dealt per damage shot).
    pub accuracy: i32,
    pub health: i32,
    pub armour: i32,
    pub gunselect: Gun,
    pub privilege: Privilege,
    pub state: ClientState,
    /// The first three bytes of the player's IPv4 address, or zeros.
    pub ip: [u8; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScoreData {
    pub team_name: CubeString,
    pub score: i32,
    /// Bases the team holds in capture modes, `None` in other modes.
    pub bases: Option<Vec<i32>>,
}

/// The ACK and version every ExtInfo reply has after the echoed request.
fn read_ack(r: &mut &[u8]) -> Result<(), ParseError> {
    if i32::sauer_read(r)? != EXT_ACK {
        return Err(ParseError::InvalidExtInfo);
    }
    match i32::sauer_read(r)? {
        EXT_VERSION => Ok(()),
        version => Err(ParseError::ExtInfoVersionMismatch(version)),
    }
}

impl ExtInfoResponse {
    /// The request this answers, as a standard client sends it.
    pub fn request(&self) -> ExtInfoRequest {
        match self {
            Self::Uptime { .. } => ExtInfoRequest::Uptime,
            Self::PlayerStats { client_number, .. } => ExtInfoRequest::PlayerStats {
                client_number: *client_number,
            },
            Self::TeamScore { .. } => ExtInfoRequest::TeamScore,
            Self::UnknownCommand { command } => ExtInfoRequest::Unknown { command: *command },
        }
    }

    /// Everything after the echoed request.
    pub(crate) fn write_to(&self, w: &mut Vec<u8>) {
        EXT_ACK.sauer_write(w);
        EXT_VERSION.sauer_write(w);
        match self {
            Self::Uptime { seconds } => seconds.sauer_write(w),
            Self::PlayerStats {
                client_number: _,
                body,
            } => match body {
                PlayerStatsBody::Error => EXT_ERROR.sauer_write(w),
                PlayerStatsBody::Ids(ids) => {
                    EXT_NO_ERROR.sauer_write(w);
                    EXT_PLAYERSTATS_RESP_IDS.sauer_write(w);
                    for id in ids {
                        id.sauer_write(w);
                    }
                }
                PlayerStatsBody::Stats(p) => {
                    EXT_NO_ERROR.sauer_write(w);
                    EXT_PLAYERSTATS_RESP_STATS.sauer_write(w);
                    p.client_num.sauer_write(w);
                    p.ping.sauer_write(w);
                    p.name.sauer_write(w);
                    p.team.sauer_write(w);
                    p.frags.sauer_write(w);
                    p.flags.sauer_write(w);
                    p.deaths.sauer_write(w);
                    p.teamkills.sauer_write(w);
                    p.accuracy.sauer_write(w);
                    p.health.sauer_write(w);
                    p.armour.sauer_write(w);
                    p.gunselect.sauer_write(w);
                    p.privilege.sauer_write(w);
                    p.state.sauer_write(w);
                    w.extend_from_slice(&p.ip);
                }
            },
            Self::TeamScore {
                game_mode,
                remaining_time,
                scores,
            } => {
                if scores.is_some() {
                    EXT_NO_ERROR
                } else {
                    EXT_ERROR
                }
                .sauer_write(w);
                game_mode.sauer_write(w);
                remaining_time.sauer_write(w);
                for score in scores.iter().flatten() {
                    score.team_name.sauer_write(w);
                    score.score.sauer_write(w);
                    match &score.bases {
                        Some(bases) => {
                            (bases.len() as i32).sauer_write(w);
                            for b in bases {
                                b.sauer_write(w);
                            }
                        }
                        None => (-1).sauer_write(w),
                    }
                }
            }
            Self::UnknownCommand { command: _ } => EXT_ERROR.sauer_write(w),
        }
    }

    pub fn from_bytes(mut buf: &[u8]) -> Result<Self, ParseError> {
        let r = &mut buf;

        if i32::sauer_read(r)? != 0 {
            return Err(ParseError::InvalidExtInfo);
        }

        Ok(match i32::sauer_read(r)? {
            EXT_UPTIME => {
                read_ack(r)?;
                Self::Uptime {
                    seconds: i32::sauer_read(r)?,
                }
            }
            EXT_PLAYERSTATS => {
                let cn = i32::sauer_read(r)?;
                read_ack(r)?;
                let body = if i32::sauer_read(r)? != EXT_NO_ERROR {
                    PlayerStatsBody::Error
                } else {
                    match i32::sauer_read(r)? {
                        EXT_PLAYERSTATS_RESP_IDS => {
                            let mut ids = Vec::new();
                            while !r.is_empty() {
                                ids.push(i32::sauer_read(r)?);
                            }
                            PlayerStatsBody::Ids(ids)
                        }
                        EXT_PLAYERSTATS_RESP_STATS => PlayerStatsBody::Stats(PlayerStats {
                            client_num: i32::sauer_read(r)?,
                            ping: i32::sauer_read(r)?,
                            name: CubeString::sauer_read(r)?,
                            team: CubeString::sauer_read(r)?,
                            frags: i32::sauer_read(r)?,
                            flags: i32::sauer_read(r)?,
                            deaths: i32::sauer_read(r)?,
                            teamkills: i32::sauer_read(r)?,
                            accuracy: i32::sauer_read(r)?,
                            health: i32::sauer_read(r)?,
                            armour: i32::sauer_read(r)?,
                            gunselect: Gun::sauer_read(r)?,
                            privilege: Privilege::sauer_read(r)?,
                            state: ClientState::sauer_read(r)?,
                            ip: [u8::sauer_read(r)?, u8::sauer_read(r)?, u8::sauer_read(r)?],
                        }),
                        _ => return Err(ParseError::InvalidExtInfo),
                    }
                };
                Self::PlayerStats {
                    client_number: (cn >= 0).then_some(cn),
                    body,
                }
            }
            EXT_TEAMSCORE => {
                read_ack(r)?;
                let error = i32::sauer_read(r)? != EXT_NO_ERROR;
                let game_mode = i32::sauer_read(r)?;
                let remaining_time = i32::sauer_read(r)?;
                let scores = if error {
                    None
                } else {
                    let mut scores = Vec::new();
                    while !r.is_empty() {
                        let team_name = CubeString::sauer_read(r)?;
                        let score = i32::sauer_read(r)?;
                        let bases = match i32::sauer_read(r)? {
                            n if n < 0 => None,
                            n => Some(
                                (0..n)
                                    .map(|_| i32::sauer_read(r))
                                    .collect::<Result<_, _>>()?,
                            ),
                        };
                        scores.push(ScoreData {
                            team_name,
                            score,
                            bases,
                        });
                    }
                    Some(scores)
                };
                Self::TeamScore {
                    game_mode,
                    remaining_time,
                    scores,
                }
            }
            command => {
                read_ack(r)?;
                if i32::sauer_read(r)? != EXT_ERROR {
                    return Err(ParseError::InvalidExtInfoType(command));
                }
                Self::UnknownCommand { command }
            }
        })
    }
}
