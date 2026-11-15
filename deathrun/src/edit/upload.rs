//! Getting a new map in: a vote names it, a player uploads it with /sendmap.

use super::vote::MapVotes;
use crate::map_state::{DeathrunState, get_server_state, update_server_items};
use crate::map_sync::MapLoads;
use crate::trap::persist;
use crate::ui;
use bytes::Bytes;
use cube_string::IntoCubeStringLossy;
use sauer_map::Map;
use sauer_proto::{channel1, data::GameMode};
use sauer_server::{Flow, Server};
use std::sync::Arc;
use tracing::{info, warn};

/// A map parsed off the main tasks, ready to replace the current one.
struct Parsed {
    state: DeathrunState,
    warnings: Vec<String>,
}

/// `/sendmap`: checks the player may upload, then parses the map in the
/// background and swaps it in.
pub(super) fn receive(server: &Arc<Server>, id: u64, data: &Bytes) -> Flow {
    let busy = get_server_state(server).read().mode.busy_reason();
    if let Some(why) = busy {
        ui::send_warn(server, id, &format!("Cannot upload a map while {why}."));
        return Flow::Cancel;
    }
    if !super::vote::may_upload(server, id) {
        ui::send_warn(
            server,
            id,
            "Only a master can upload a map, unless the server is open.",
        );
        return Flow::Cancel;
    }
    // The map is here; the voter no longer has to hurry.
    MapVotes::get(server).stop_timer(id);

    server.broadcast(&channel1::ServMsg {
        text: format!(
            "\x0C1[MAP] \x0C7Receiving map from \x0C5{}\x0C7 ({} KB). Processing...",
            ui::player_name(server, id),
            data.len() / 1024
        )
        .lossy_cubestring(),
    });

    let server = Arc::clone(server);
    let data = data.clone();
    tokio::spawn(async move {
        let size = data.len();
        match tokio::task::spawn_blocking(move || parse(&data)).await {
            Ok(Ok(parsed)) => install(&server, id, parsed, size),
            Ok(Err(e)) => {
                warn!("id {id} sent an invalid map: {e}");
                MapVotes::get(&server).cancel(&server, id, "the map could not be read");
            }
            Err(e) => {
                warn!("parsing the map from id {id} panicked: {e}");
                MapVotes::get(&server).cancel(&server, id, "the map could not be read");
            }
        }
    });
    Flow::Cancel
}

fn parse(data: &[u8]) -> Result<Parsed, String> {
    let start = std::time::Instant::now();
    let mut map = Map::from_bytes(data).map_err(|e| e.to_string())?;
    let parsed_in = start.elapsed();

    let loaded = persist::ingest(&mut map);
    let mut state = DeathrunState {
        map,
        protected: loaded.protected(),
        traps: loaded.traps,
        vault: loaded.vault,
        record_generation: loaded.generation,
        ..Default::default()
    };
    let mut warnings = loaded.warnings;
    // Entity links dropped while loading, or a vault left behind by an
    // offline /mapenlarge: write the fixed-up state back into the map.
    let mut sync = persist::Sync::default();
    let fixed = persist::relocate_if_needed(&mut state, &mut sync).and_then(|()| {
        if warnings.is_empty() && sync.is_empty() {
            Ok(())
        } else {
            persist::save(&mut state, &mut sync)
        }
    });
    if let Err(e) = fixed {
        warnings.push(format!("Could not update the trap vault: {e}"));
    }

    info!(
        "Map loaded: [Parse: {parsed_in:?}] [Total: {:?}]",
        start.elapsed()
    );
    Ok(Parsed { state, warnings })
}

/// Makes the parsed map the server's and sends it to everyone.
fn install(server: &Arc<Server>, id: u64, parsed: Parsed, size: usize) {
    let Parsed { state, warnings } = parsed;
    let traps = state.traps.len();
    let world_size = state.map.size;
    {
        let mut s = get_server_state(server).write();
        // Someone started editing or placing while the map was parsed.
        if let Some(why) = s.mode.busy_reason() {
            drop(s);
            let msg = format!("Map upload dropped: {why}. Send it again later.");
            ui::send_warn(server, id, &msg);
            // A voter gets their time back to send it again.
            MapVotes::get(server).start_timer(server, id);
            return;
        }
        update_server_items(&state.map, server);
        *s = state;
    }
    // Everyone gets this map below, voters too.
    MapVotes::get(server).end_all(server);
    let loads = MapLoads::get(server);
    // Named as the uploader's client has it (their vote, if they voted),
    // so everyone loads it with that map's .cfg.
    let name = loads.name_of(id).unwrap_or_default();
    info!("id {id} uploaded a map (world_size={world_size}); state loaded");
    {
        let mut game = server.game.write();
        game.map_name = name;
        game.mode = GameMode::CoopEdit;
    }

    server.broadcast(&channel1::ServMsg {
        text: format!(
            "\x0C1[MAP] \x0C7Loaded \x0C5{traps}\x0C7 traps ({} KB map).",
            size / 1024
        )
        .lossy_cubestring(),
    });
    for w in warnings {
        server.broadcast(&channel1::ServMsg {
            text: format!("\x0C6[TRAP]\x0C7 {w}").lossy_cubestring(),
        });
    }
    for client in server.joined_ids() {
        loads.send(server, client);
    }
    ui::send(server, id, ui::body("Map successfully uploaded!"));
}

/// A map vote: the voter loads the map on their own, then uploads it.
pub(super) fn vote(server: &Arc<Server>, id: u64, packet: &channel1::MapVote) -> Flow {
    if packet.mode != GameMode::CoopEdit {
        return Flow::Cancel;
    }
    let busy = get_server_state(server).read().mode.busy_reason();
    if let Some(why) = busy {
        ui::send_warn(server, id, &format!("Cannot vote for a map while {why}."));
        return Flow::Cancel;
    }
    // A map file still on its way would load over the voted map.
    if MapLoads::get(server).is_loading(id) {
        ui::send_warn(server, id, "Wait until the map has loaded.");
        return Flow::Cancel;
    }
    let votes = MapVotes::get(server);
    if !votes.may_vote(server, id) {
        ui::send_warn(
            server,
            id,
            "Only a master, or someone who could claim master, can pick a map.",
        );
        return Flow::Cancel;
    }
    votes.start(server, id, packet.map_name.clone());
    Flow::Cancel
}
