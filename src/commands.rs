//! Client commands `/capes` and `/wp` registered via `register_client_commands` and handled in `command`.

use crate::config::ModConfig;
use crate::physics::style::{CapeMaterial, CapeShape};
use crate::physics::vanilla::CapePhysicsMode;
use crate::utilities::waypoints::{Waypoint, WaypointStore, WAYPOINT_PALETTE, sanitize_name};
use mod_api::{ClientHost, Command, Text};

pub fn registered_commands() -> Vec<Command> {
    vec![
        Command::new("capes"),
        Command::new("capes reload"),
        Command::new("capes list"),
        Command::new("capes equip <id:word>"),
        Command::new("capes physics <mode:word>"),
        Command::new("capes shape <shape:word>"),
        Command::new("capes material <material:word>"),
        Command::new("capes player <player:word> <cape:word>"),
        Command::new("capes photo"),
        Command::new("capes zoom <factor:number>"),
        Command::new("wp list"),
        Command::new("wp add <name:text>"),
        Command::new("wp remove <name:text>"),
        Command::new("wp clear"),
        Command::new("wp toggle"),
    ]
}

pub enum CommandAction {
    OpenWardrobe,
    ReloadCapes,
    SaveConfig,
    SaveWaypoints,
    TogglePhotoMode,
}

fn msg(host: &mut dyn ClientHost, text: impl Into<String>) {
    let _ = host.chat_line(Text::literal(format!("[Capes] {}", text.into())));
}

/// Parses and executes `/capes ...` or `/wp ...`. Returns `true` if handled (`Flow::Cancel`).
pub fn handle_command(
    host: &mut dyn ClientHost,
    raw_cmd: &str,
    cfg: &mut ModConfig,
    cape_ids: &[String],
    waypoints: &mut WaypointStore,
    now_ms: u64,
    actions: &mut Vec<CommandAction>,
) -> bool {
    let cmd = raw_cmd.trim().strip_prefix('/').unwrap_or(raw_cmd.trim());
    let parts: Vec<&str> = cmd.split_whitespace().collect();
    let Some(&head) = parts.first() else {
        return false;
    };

    if head.eq_ignore_ascii_case("capes") {
        match parts.get(1).copied().map(|s| s.to_ascii_lowercase()).as_deref() {
            None => {
                actions.push(CommandAction::OpenWardrobe);
                msg(host, "Opening Cape Wardrobe...");
            }
            Some("reload") => {
                actions.push(CommandAction::ReloadCapes);
                msg(host, "Reloaded local capes folder.");
            }
            Some("list") => {
                msg(host, format!("Capes ({}): {}", cape_ids.len(), cape_ids.join(", ")));
            }
            Some("equip") => {
                let Some(target) = parts.get(2) else {
                    msg(host, "Usage: /capes equip <cape_id>");
                    return true;
                };
                if cape_ids.iter().any(|id| id == target) {
                    cfg.equipped_cape = (*target).to_owned();
                    actions.push(CommandAction::SaveConfig);
                    msg(host, format!("Equipped cape '{}'.", cfg.equipped_cape));
                } else {
                    msg(host, format!("Unknown cape '{}'. Use /capes list.", target));
                }
            }
            Some("physics") => {
                let Some(val) = parts.get(2).and_then(|s| CapePhysicsMode::from_name(s)) else {
                    msg(host, "Physics modes: vanilla, stick, cloth");
                    return true;
                };
                cfg.physics_mode = val as u8;
                actions.push(CommandAction::SaveConfig);
                msg(host, format!("Cape physics set to {}.", val.label()));
            }
            Some("shape") => {
                let Some(val) = parts.get(2).and_then(|s| CapeShape::from_name(s)) else {
                    msg(host, "Shapes: classic, tattered, pointed, short, royal, tassels");
                    return true;
                };
                cfg.shape = val as u8;
                actions.push(CommandAction::SaveConfig);
                msg(host, format!("Cape shape set to {}.", val.label()));
            }
            Some("material") => {
                let Some(val) = parts.get(2).and_then(|s| CapeMaterial::from_name(s)) else {
                    msg(host, "Materials: cloth, silk, leather, chainmail");
                    return true;
                };
                cfg.material = val as u8;
                actions.push(CommandAction::SaveConfig);
                msg(host, format!("Cape material set to {}.", val.label()));
            }
            Some("player") => {
                let (Some(player_name), Some(cape_id)) = (parts.get(2), parts.get(3)) else {
                    msg(host, "Usage: /capes player <player_name> <cape_id|clear>");
                    return true;
                };
                let key = player_name.to_ascii_lowercase();
                if cape_id.eq_ignore_ascii_case("clear") {
                    cfg.player_capes.remove(&key);
                    actions.push(CommandAction::SaveConfig);
                    msg(host, format!("Cleared cape override for {}.", player_name));
                } else if cape_ids.iter().any(|id| id == cape_id) {
                    cfg.player_capes.insert(key, (*cape_id).to_owned());
                    actions.push(CommandAction::SaveConfig);
                    msg(host, format!("Assigned '{}' to {}.", cape_id, player_name));
                } else {
                    msg(host, format!("Unknown cape '{}'.", cape_id));
                }
            }
            Some("photo") => {
                actions.push(CommandAction::TogglePhotoMode);
            }
            Some("zoom") => {
                if let Some(val) = parts.get(2).and_then(|s| s.parse::<f32>().ok()) {
                    cfg.zoom.default_factor = val.clamp(1.5, 50.0);
                    actions.push(CommandAction::SaveConfig);
                    msg(host, format!("Default zoom factor set to {:.1}x.", cfg.zoom.default_factor));
                } else {
                    msg(host, "Usage: /capes zoom <1.5..50>");
                }
            }
            _ => {
                msg(host, "Subcommands: equip, physics, shape, material, player, list, reload, photo, zoom");
            }
        }
        return true;
    }

    if head.eq_ignore_ascii_case("wp") {
        match parts.get(1).copied().map(|s| s.to_ascii_lowercase()).as_deref() {
            Some("list") | None => {
                if waypoints.items.is_empty() {
                    msg(host, "No waypoints saved.");
                } else {
                    let names: Vec<String> = waypoints
                        .items
                        .iter()
                        .take(15)
                        .map(|w| format!("{} ({:.0}, {:.0}, {:.0})", w.name, w.x, w.y, w.z))
                        .collect();
                    msg(host, format!("Waypoints ({}): {}", waypoints.items.len(), names.join("; ")));
                }
            }
            Some("add") => {
                let raw_name = parts[2..].join(" ");
                let name = sanitize_name(&raw_name);
                if let Some(player) = host.local_player() {
                    let ent = player.entity();
                    let pos = ent.position(host).unwrap_or([0.0, 64.0, 0.0]);
                    let dim = ent
                        .level(host)
                        .map_or("minecraft:overworld", |l| l.dimension_id());
                    let color = WAYPOINT_PALETTE[waypoints.items.len() % WAYPOINT_PALETTE.len()];
                    if waypoints.add(Waypoint {
                        name: name.clone(),
                        x: pos[0],
                        y: pos[1],
                        z: pos[2],
                        dimension: dim.to_owned(),
                        rgb: color,
                        visible: true,
                        is_death: false,
                        created_ms: now_ms,
                    }) {
                        actions.push(CommandAction::SaveWaypoints);
                        msg(host, format!("Added waypoint '{}' at {:.1}, {:.1}, {:.1}.", name, pos[0], pos[1], pos[2]));
                    } else {
                        msg(host, "Waypoint limit (500) reached.");
                    }
                }
            }
            Some("remove") => {
                let target = parts[2..].join(" ");
                if waypoints.remove_by_name(&target) {
                    actions.push(CommandAction::SaveWaypoints);
                    msg(host, format!("Removed waypoint '{}'.", target));
                } else {
                    msg(host, format!("Waypoint '{}' not found.", target));
                }
            }
            Some("clear") => {
                waypoints.items.clear();
                actions.push(CommandAction::SaveWaypoints);
                msg(host, "Cleared all waypoints.");
            }
            Some("toggle") => {
                cfg.waypoints.enabled = !cfg.waypoints.enabled;
                actions.push(CommandAction::SaveConfig);
                msg(
                    host,
                    if cfg.waypoints.enabled {
                        "Waypoints enabled."
                    } else {
                        "Waypoints disabled."
                    },
                );
            }
            _ => {
                msg(host, "Usage: /wp <list|add <name>|remove <name>|clear|toggle>");
            }
        }
        return true;
    }

    false
}
