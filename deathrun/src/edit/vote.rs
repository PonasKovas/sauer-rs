//! Map votes: the voter alone loads the voted map, then uploads it with
//! /sendmap. Until then their client has a different map than everyone
//! else, so it gets no map edits, and it's shown master so the client lets
//! it /sendmap while spectating.

use crate::ui;
use cube_string::CubeString;
use parking_lot::Mutex;
use sauer_proto::data::{GameMode, MasterMode, Privilege};
use sauer_proto::{MessageSet, channel1, msg};
use sauer_server::{Server, Status};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// What a client with another map loaded must not get.
const MAP_EDITS: MessageSet = MessageSet::of(&[
    msg::N_EDITENT,
    msg::N_EDITF,
    msg::N_EDITT,
    msg::N_EDITM,
    msg::N_FLIP,
    msg::N_COPY,
    msg::N_PASTE,
    msg::N_ROTATE,
    msg::N_REPLACE,
    msg::N_DELCUBE,
    msg::N_EDITVAR,
    msg::N_EDITVSLOT,
    msg::N_UNDO,
    msg::N_REDO,
    msg::N_REMIP,
    msg::N_NEWMAP,
]);

/// How long the voter has to /sendmap.
const TIMEOUT_SECS: u64 = 15;
/// Seconds left when the voter is reminded.
const COUNTDOWN: [u64; 5] = [10, 5, 3, 2, 1];

struct Vote {
    map: CubeString,
    /// The running countdown, if any; a countdown that finds another (or
    /// none) here has been replaced and stops.
    timer: Option<u64>,
}

#[derive(Default)]
pub struct MapVotes {
    votes: Mutex<HashMap<u64, Vote>>,
    next_timer: AtomicU64,
}

impl MapVotes {
    pub fn get(server: &Server) -> &Self {
        server
            .extra
            .get()
            .expect("DeathrunEdit::init sets up MapVotes")
    }

    pub fn any(&self) -> bool {
        !self.votes.lock().is_empty()
    }

    pub fn has(&self, id: u64) -> bool {
        self.votes.lock().contains_key(&id)
    }

    /// Masters vote, and so does whoever could claim master (like the
    /// engine: not spectating, nobody else privileged). A voter may vote again.
    pub fn may_vote(&self, server: &Server, id: u64) -> bool {
        if self.has(id) || server.get_privilege(id) >= Privilege::Master {
            return true;
        }
        let spectating = server
            .players
            .with(id, |p| p.status == Status::Spectator)
            .unwrap_or(true);
        let taken = server
            .players
            .any(|other, p| other != id && p.privilege != Privilege::None);
        !spectating && !taken
    }

    /// `id` votes for `map`: only their client loads it, until they upload it.
    pub fn start(&self, server: &Arc<Server>, id: u64, map: CubeString) {
        let is_new = {
            let mut votes = self.votes.lock();
            let is_new = !votes.contains_key(&id);
            votes.insert(
                id,
                Vote {
                    map: map.clone(),
                    timer: None,
                },
            );
            is_new
        };
        if is_new {
            server.set_send_filter(id, MAP_EDITS);
            server.set_spectator(id, true);
            server.set_shown_privilege(id, Privilege::Master);
        }
        server.send(
            id,
            &channel1::MapChange {
                map_name: map.clone(),
                mode: GameMode::CoopEdit,
                has_items: false,
            },
        );
        let name = map.strip_colors().to_utf8();
        ui::broadcast_map_vote(server, &ui::player_name(server, id), &name);
        ui::send_map_vote_started(server, id, &name, TIMEOUT_SECS);
        self.start_timer(server, id);
    }

    /// (Re)starts `id`'s countdown; the vote is cancelled when it runs out.
    pub fn start_timer(&self, server: &Arc<Server>, id: u64) {
        let token = self.next_timer.fetch_add(1, Ordering::Relaxed);
        match self.votes.lock().get_mut(&id) {
            Some(vote) => vote.timer = Some(token),
            None => return,
        }
        let server = Arc::clone(server);
        tokio::spawn(async move {
            let start = tokio::time::Instant::now();
            let votes = Self::get(&server);
            for left in COUNTDOWN {
                tokio::time::sleep_until(start + Duration::from_secs(TIMEOUT_SECS - left)).await;
                if !votes.timer_is(id, token) {
                    return;
                }
                ui::send_map_vote_countdown(&server, id, left);
            }
            tokio::time::sleep_until(start + Duration::from_secs(TIMEOUT_SECS)).await;
            votes.cancel_if(&server, id, "no map was sent in time", |v| {
                v.timer == Some(token)
            });
        });
    }

    fn timer_is(&self, id: u64, token: u64) -> bool {
        self.votes
            .lock()
            .get(&id)
            .is_some_and(|v| v.timer == Some(token))
    }

    /// The voter's map arrived: no more countdown while it's loaded.
    pub fn stop_timer(&self, id: u64) {
        if let Some(vote) = self.votes.lock().get_mut(&id) {
            vote.timer = None;
        }
    }

    /// Ends `id`'s vote and puts them back on the server's map.
    pub fn cancel(&self, server: &Arc<Server>, id: u64, why: &str) {
        self.cancel_if(server, id, why, |_| true);
    }

    /// Like `cancel`, if `id`'s vote passes `check` (in the same lock, so
    /// nothing changes it in between).
    fn cancel_if(
        &self,
        server: &Arc<Server>,
        id: u64,
        why: &str,
        check: impl FnOnce(&Vote) -> bool,
    ) {
        {
            let mut votes = self.votes.lock();
            if !votes.get(&id).is_some_and(check) {
                return;
            }
            votes.remove(&id);
        }
        release(server, id);
        ui::send_map_vote_cancelled(server, id, why);
        crate::map_sync::send_map_file(server, id);
    }

    /// A map was installed and is going out to everyone, so every vote is
    /// over. Returns the name `uploader` voted for, if they did.
    pub fn end_all(&self, server: &Server, uploader: u64) -> Option<CubeString> {
        let votes = std::mem::take(&mut *self.votes.lock());
        for &id in votes.keys() {
            release(server, id);
        }
        votes
            .into_iter()
            .find(|(id, _)| *id == uploader)
            .map(|(_, v)| v.map)
    }

    /// The voter left; nothing to undo on their side.
    pub fn forget(&self, id: u64) {
        self.votes.lock().remove(&id);
    }
}

/// `id` gets map edits and their real privilege again. Their client still
/// has the voted map until a map file reaches it.
fn release(server: &Server, id: u64) {
    server.set_send_filter(id, MessageSet::EMPTY);
    server.set_shown_privilege(id, Privilege::None);
    // Their N_MAPCHANGE reset everyone's life sequence on their client, so
    // they and the others would drop each other's positions.
    server.send_resume(id);
}

/// Who may upload a map: anyone on an open server, masters, and voters.
pub fn may_upload(server: &Server, id: u64) -> bool {
    server.master_mode() == MasterMode::Open
        || server.get_privilege(id) >= Privilege::Master
        || MapVotes::get(server).has(id)
}
