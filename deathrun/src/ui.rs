use cube_string::CubeString;
use sauer_server::Server;
pub use sauer_server::ui::*;

fn b() -> cube_string::CubeStringBuilder {
    CubeString::builder()
}

/// A player's name without colors, for messages. "Someone" once they left.
pub fn player_name(server: &Server, id: u64) -> String {
    server
        .players
        .with(id, |p| p.name.strip_colors().to_utf8())
        .unwrap_or_else(|| "Someone".to_string())
}

// ─── Game event messages ──────────────────────────────────────────────────────

pub fn broadcast_trap_edit_started(server: &Server, trap_idx: usize) {
    broadcast_banner(
        server,
        &[
            header(&format!("TRAP {} EDIT MODE", trap_idx)),
            body("  You are now editing this trap's active state."),
            body("  Any geometry, texture, and entity changes you make"),
            body("  within the bounds of your edits will be recorded."),
            tip("#tedit", "save your changes and return to normal mode"),
        ],
    );
}

pub fn broadcast_round_start(server: &Server, evil_name: Option<&str>) {
    if let Some(name) = evil_name {
        broadcast_banner(
            server,
            &[
                header("ROUND STARTED"),
                b().color(THEME.evil)
                    .push_str("  Terrorist: ")
                    .color(THEME.hi)
                    .push_str(name)
                    .build(),
                b().color(THEME.good)
                    .push_str("  Good team")
                    .color(THEME.body)
                    .push_str(": reach the end alive!")
                    .build(),
            ],
        );
    } else {
        broadcast_banner(
            server,
            &[
                header("PRACTICE MODE"),
                body("  Respawn freely - no terrorist yet."),
                b().color(THEME.dim)
                    .push_str("  Waiting for more players...")
                    .build(),
            ],
        );
    }
}

pub fn broadcast_round_over(server: &Server, winner: &str, top_times: &[(String, f32)]) {
    let mut lines = vec![
        header("ROUND OVER"),
        b().color(THEME.hi)
            .push_str("  Winner: ")
            .color(THEME.accent)
            .push_str(winner)
            .build(),
    ];

    if !top_times.is_empty() {
        lines.push(section("Top Times"));
        for (i, (name, time)) in top_times.iter().enumerate() {
            lines.push(
                b().color(THEME.dim)
                    .push_str(&format!("    {}. ", i + 1))
                    .color(THEME.good)
                    .push_str(name)
                    .color(THEME.dim)
                    .push_str(" - ")
                    .color(THEME.hi)
                    .push_str(&format!("{:.2}s", time))
                    .build(),
            );
        }
    }

    broadcast_banner(server, &lines);
}

/// Everyone else keeps editing; this only says a new map may be coming.
pub fn broadcast_map_vote(server: &Server, player_name: &str, map_name: &str) {
    broadcast(
        server,
        b().color(THEME.hi)
            .push_str(player_name)
            .color(THEME.body)
            .push_str(" selected map ")
            .color(THEME.hi)
            .push_str(map_name)
            .color(THEME.body)
            .push_str(" and may upload it soon.")
            .build(),
    );
}

pub fn send_map_vote_started(server: &Server, id: u64, map_name: &str, secs: u64) {
    send_banner(
        server,
        id,
        &[
            header("MAP VOTE"),
            b().color(THEME.body)
                .push_str("  You loaded ")
                .color(THEME.hi)
                .push_str(map_name)
                .color(THEME.body)
                .push_str(". Only you see it until you upload it.")
                .build(),
            tip(
                "/sendmap",
                &format!("upload it for everyone (within {secs}s)"),
            ),
            tip("/spectator 0", "cancel and go back to the server's map"),
        ],
    );
}

pub fn send_map_vote_countdown(server: &Server, id: u64, secs: u64) {
    send(
        server,
        id,
        b().color(THEME.warn)
            .push_str(&format!("{secs}s "))
            .color(THEME.body)
            .push_str("left to ")
            .color(THEME.hi)
            .push_str("/sendmap")
            .build(),
    );
}

pub fn send_map_vote_cancelled(server: &Server, id: u64, why: &str) {
    send_warn(
        server,
        id,
        &format!("Map vote cancelled: {why}. Loading the server's map."),
    );
}

// ─── Welcome messages ─────────────────────────────────────────────────────────

/// The host's notes (see `ServerNotes`) as wall lines, indented like the rest.
pub fn note_lines(notes: &[CubeString]) -> impl Iterator<Item = CubeString> + '_ {
    notes.iter().map(|n| {
        let mut line = b().color(THEME.body).push_str("  ").build();
        line.extend(n.as_bytes().iter().copied());
        line
    })
}

fn server_notes(server: &Server) -> Vec<CubeString> {
    server
        .extra
        .get::<crate::ServerNotes>()
        .map(|n| note_lines(&n.0).collect())
        .unwrap_or_default()
}

pub fn send_welcome_edit(server: &Server, id: u64) {
    let mut lines = vec![
        // Newest lines end up at the bottom of the console, so the most
        // important info goes last.
        section("Saving"),
        tip(
            "/savemap",
            "like a normal map. It must be edited on deathrun server for the traps to work.",
        ),
        body(""),
        b().color(THEME.evil)
            .push_str("  WARNING: DO NOT /savemap while ANY trap is active!")
            .build(),
        b().color(THEME.dim)
            .push_str("  Wait for all triggered traps to finish and revert first,")
            .build(),
        b().color(THEME.dim)
            .push_str("  otherwise the map will be permanently broken.")
            .build(),
        section("Trap commands  (aim at a wall first)"),
        tip("#help", "list all server commands"),
    ];
    // Newest at the bottom, so the first command shows last.
    for c in crate::trap::commands::Command::ALL.into_iter().rev() {
        let usage = match c.usage() {
            "" => c.name().to_string(),
            u => format!("{} {u}", c.name()),
        };
        lines.push(tip(&usage, c.desc()));
    }
    lines.extend([
        section("Getting started"),
        body("  Just start editing, or"),
        tip(
            "/map",
            "select local map to start editing (/sendmap afterwards to start editing)",
        ),
    ]);
    lines.extend(server_notes(server));
    lines.push(body("  Build and test Deathrun maps here."));
    lines.push(header("DEATHRUN EDIT SERVER"));
    send_banner(server, id, &lines);
}

pub fn send_welcome_play(server: &Server, id: u64, map_name: Option<&str>, is_solo: bool) {
    // Most important info last, it stays visible the longest in the console.
    let mut lines = vec![if is_solo {
        b().color(THEME.dim)
            .push_str("  Practice mode - respawn freely until more players join.")
            .build()
    } else {
        body("  One life per round. Don't die!")
    }];

    if let Some(name) = map_name {
        lines.push(
            b().color(THEME.dim)
                .push_str("  Map: ")
                .color(THEME.hi)
                .push_str(name)
                .build(),
        );
    }

    lines.push(
        b().color(THEME.good)
            .push_str("  Good")
            .color(THEME.body)
            .push_str(": complete the map alive or kill the terrorist!")
            .build(),
    );
    lines.push(
        b().color(THEME.evil)
            .push_str("  Terrorist")
            .color(THEME.body)
            .push_str(": controls traps, tries to stop the good team.")
            .build(),
    );
    lines.extend(server_notes(server));
    lines.push(header("DEATHRUN"));

    send_banner(server, id, &lines);
}
