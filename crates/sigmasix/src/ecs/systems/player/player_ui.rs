//! In-game HUD (`assets/ui/hud.yml`): weapon, health, ammo, reload and weapon slots of the
//! player controlled on this machine. Reads replicated components only, so it works on clients.

use raylib::ffi::{self, Color};
use sigma_ecs::Registry;
use sigma_ui::Screen;

use crate::components::{AmmoType, Inventory, Magazine, Player, Weapon};
use crate::core::system::System;
use crate::net::local_player;
use super::blueprint_ui::BlueprintUi;

const ICONS: &str = "../tds-modern-gui-pixel-art/PNG/HUD/WEAPON ICONS/";
const ACTIVE: Color = Color
{
    r: 255,
    g: 255,
    b: 255,
    a: 255,
};
const INACTIVE: Color = Color
{
    r: 110,
    g: 110,
    b: 110,
    a: 255,
};

/// HUD name and icon (relative to the .yml) of the weapon firing `t`.
fn weapon_look(t: AmmoType) -> (&'static str, &'static str)
{
    match t
    {
        AmmoType::Pistol => ("PISTOLET", "Pistol HUD.png"),
        AmmoType::Rifle => ("FUSIL", "SMG HUD.png"),
        AmmoType::Shotgun => ("POMPE", "MG HUD.png"),
    }
}

pub struct PlayerUISystem
{
    hud:          Screen,
    blueprint:    BlueprintUi,
    /// Client-side reload timer: (start time, rounds when it started). Only `reloading` is
    /// replicated, so progress restarts at each start and each loaded round (shotgun).
    reload_start: Option<(f64, i32)>,
}

impl PlayerUISystem
{
    /// Loads the HUD screen: call after the window is created.
    pub fn new(path: &str) -> Self
    {
        Self
        {
            hud:          Screen::new(path),
            blueprint:    BlueprintUi::default(),
            reload_start: None,
        }
    }

    fn reload_progress(&mut self, weapon: &Weapon, mag: &Magazine) -> Option<f32>
    {
        if !mag.reloading
        {
            self.reload_start = None;
            return None;
        }
        let now = unsafe { ffi::GetTime() };
        if self.reload_start.is_none_or(|(_, rounds)| rounds != mag.current)
        { self.reload_start = Some((now, mag.current)); }
        let (start, _) = self.reload_start?;
        Some(if weapon.reload_time > 0.0
        { ((now - start) as f32 / weapon.reload_time).min(1.0) }
        else
        { 1.0 })
    }
}

impl System for PlayerUISystem
{
    fn draw_ui(&mut self, r: &mut Registry)
    {
        let Some(e) = local_player(r)
        else
        { return; };
        let player    = r.try_get_untracked::<Player>(e).map(|p| (p.health, p.max_health));
        let weapon    = r.try_get_untracked::<Weapon>(e).map(|w| *w);
        let mag       = r.try_get_untracked::<Magazine>(e).map(|m| *m);
        let inventory = r.try_get_untracked::<Inventory>(e).map(|i| i.clone());

        if let Some((health, max)) = player
        {
            self.hud.set_text("hp_text", &health.max(0).to_string());
            if let Some(bar) = self.hud.find("hp_bar")
            {
                bar.max   = max.max(1) as f32;
                bar.value = health as f32;
            }
        }

        // Unarmed: no weapon panel content.
        self.hud.set_visible("weapon_icon", weapon.is_some());
        if let (Some(weapon), Some(mag)) = (weapon, mag)
        {
            let (name, icon) = weapon_look(weapon.ammo_type);
            let reserve = inventory
                .as_ref()
                .map_or(0, |i| i.reserve[weapon.ammo_type as usize]);
            self.hud.set_text("weapon_name", name);
            self.hud.set_image("weapon_icon", &format!("{ICONS}{icon}"));
            self.hud.set_text("ammo_text", &mag.current.to_string());
            self.hud.set_text("reserve_text", &format!("/{reserve}"));

            let progress = self.reload_progress(&weapon, &mag);
            self.hud.set_visible("reload", progress.is_some());
            self.hud.set_value("reload_bar", progress.unwrap_or(0.0));
            if let Some(icon) = self.hud.find("weapon_icon")
            {
                icon.tint = if progress.is_some()
                { INACTIVE }
                else
                { ACTIVE };
            }
        }

        // Slots: icon of each carried weapon, the one in hand lit, the others dimmed.
        for slot in 0..3
        {
            let content = inventory.as_ref().and_then(|i| i.slots[slot]);
            let active  = inventory.as_ref().is_some_and(|i| i.active_slot == slot);
            let icon_id = format!("slot{slot}_icon");
            self.hud.set_visible(&icon_id, content.is_some());
            if let Some((w, _)) = content
            { self.hud.set_image(&icon_id, &format!("{ICONS}{}", weapon_look(w.ammo_type).1)); }
            for id in [format!("slot{slot}"), icon_id]
            {
                if let Some(el) = self.hud.find(&id)
                {
                    el.tint = if active
                    { ACTIVE }
                    else
                    { INACTIVE };
                }
            }
        }

        self.blueprint.receive(r, &mut self.hud);
        self.hud.draw();
        self.blueprint.draw();
    }
}
