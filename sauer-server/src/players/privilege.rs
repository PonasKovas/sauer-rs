use crate::Server;
use sauer_proto::{
    channel1::CurrentMaster,
    data::{MasterClient, MasterMode, Privilege},
};

impl Server {
    pub fn master_mode(&self) -> MasterMode {
        self.game.read().master_mode
    }

    /// Sets the master mode and broadcasts the updated master state to everyone.
    pub fn set_master_mode(&self, mode: MasterMode) {
        self.game.write().master_mode = mode;
        self.broadcast_current_master();
    }

    /// The master state as `viewer`'s client is shown it: their own entry
    /// is raised to their shown privilege.
    fn build_current_master(&self, viewer: u64) -> CurrentMaster {
        let master_mode = self.master_mode();
        let clients = self.players.filter_map(|id, p| {
            let privilege = if id == viewer {
                p.privilege.max(p.shown_privilege)
            } else {
                p.privilege
            };
            if privilege == Privilege::None {
                return None;
            }
            self.get_cn(id).map(|cn| MasterClient {
                client_num: cn,
                privilege,
            })
        });
        CurrentMaster {
            master_mode,
            clients,
        }
    }

    /// Sends the current master state to a single client (call during welcome).
    pub fn send_current_master(&self, id: u64) {
        self.send(id, self.build_current_master(id));
    }

    /// Sends the current master state to all joined clients.
    pub fn broadcast_current_master(&self) {
        for id in self.joined_ids() {
            self.send_current_master(id);
        }
    }

    /// Returns a player's current privilege level.
    pub fn get_privilege(&self, id: u64) -> Privilege {
        self.players
            .with(id, |p| p.privilege)
            .unwrap_or(Privilege::None)
    }

    /// Sets a player's privilege level and broadcasts the updated master list to everyone.
    pub fn set_privilege(&self, id: u64, privilege: Privilege) {
        self.players.with_mut(id, |p| p.privilege = privilege);
        self.broadcast_current_master();
    }

    /// Shows `id`'s own client at least `privilege`, so it allows what that
    /// privilege does (like `/sendmap` while spectating). The server still
    /// goes by the real one, and others see the real one.
    /// `Privilege::None` shows the real one again.
    pub fn set_shown_privilege(&self, id: u64, privilege: Privilege) {
        self.players
            .with_mut(id, |p| p.shown_privilege = privilege);
        self.send_current_master(id);
    }
}
