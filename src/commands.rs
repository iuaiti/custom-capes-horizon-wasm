//! Client commands `/capes` registered via `register_client_commands` and handled in `command`.

use crate::config::{ModConfig, ParticleEffectKind};
use crate::physics::style::{CapeMaterial, CapeShape};
use crate::physics::vanilla::CapePhysicsMode;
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
        Command::new("capes particles <effect:word>"),
        Command::new("capes player <player:word> <cape:word>"),
    ]
}

pub enum CommandAction {
    OpenWardrobe,
    ReloadCapes,
    SaveConfig,
}

fn msg(host: &mut dyn ClientHost, text: impl Into<String>) {
    let _ = host.chat_line(Text::literal(format!("[Capes] {}", text.into())));
}

/// Parses and executes `/capes ...`. Returns `true` if handled (`Flow::Cancel`).
pub fn handle_command(
    host: &mut dyn ClientHost,
    raw_cmd: &str,
    cfg: &mut ModConfig,
    cape_ids: &[String],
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
            Some("particles") => {
                let Some(val) = parts.get(2).and_then(|s| ParticleEffectKind::from_name(s)) else {
                    msg(
                        host,
                        "Particles: off, souls, embers, soul_fire, snow, sparkles, hearts, notes, magic, glow, cherry",
                    );
                    return true;
                };
                cfg.particle_effect = val as u8;
                cfg.particles_enabled = val != ParticleEffectKind::None;
                actions.push(CommandAction::SaveConfig);
                msg(host, format!("Cape particles set to {}.", val.label()));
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
            _ => {
                msg(
                    host,
                    "Subcommands: equip, physics, shape, material, particles, player, list, reload",
                );
            }
        }
        return true;
    }

    false
}
