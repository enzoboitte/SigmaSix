//! Weapon switching (1 / 2 / 3) and timed reloading (R, or automatic on an empty magazine),
//! run by the simulation (server or solo).

use raylib::ffi::KeyboardKey;
use sigma_ecs::Registry;

use crate::components::{Inventory, Magazine, Weapon, WeaponState};
use crate::core::input;
use crate::core::system::System;

const SLOT_KEYS: [KeyboardKey; 3] = [
    KeyboardKey::KEY_ONE,
    KeyboardKey::KEY_TWO,
    KeyboardKey::KEY_THREE,
];

/// Stores the weapon in hand in its slot and takes the one in `slot`.
/// Returns false (nothing changed) if `slot` is the active one, out of range or empty.
fn switch_weapon(
    inv: &mut Inventory,
    hand: &mut (Weapon, Magazine),
    state: &mut WeaponState,
    slot: usize,
) -> bool
{
    if slot == inv.active_slot || !inv.slots.get(slot).is_some_and(Option::is_some)
    { return false; }
    // A burst or reload in progress must not carry over to the other weapon.
    state.burst_left = 0;
    state.reload_left = 0.0;
    hand.1.reloading = false;
    inv.slots[inv.active_slot] = Some(*hand);
    *hand = inv.slots[slot].expect("checked above");
    inv.active_slot = slot;
    true
}

fn can_reload(inv: &Inventory, weapon: &Weapon, mag: &Magazine) -> bool
{ mag.current < mag.max && inv.reserve[weapon.ammo_type as usize] > 0 }

/// Moves rounds from the reserve of the weapon's ammo type into its magazine: one round
/// if `reload_per_round`, else as many as fit. Returns false if nothing moved.
fn reload(inv: &mut Inventory, weapon: &Weapon, mag: &mut Magazine) -> bool
{
    let reserve = &mut inv.reserve[weapon.ammo_type as usize];
    let mut moved = (mag.max - mag.current).min(*reserve).max(0);
    if weapon.reload_per_round
    { moved = moved.min(1); }
    if moved == 0
    { return false; }
    *reserve -= moved;
    mag.current += moved;
    true
}

/// Advances the reload: starts it on request or when the magazine is empty, puts the
/// round(s) in when the timer ends, and for per-round weapons goes on with the next round.
fn tick_reload(
    inv: &mut Inventory,
    hand: &mut (Weapon, Magazine),
    state: &mut WeaponState,
    dt: f32,
    wants: bool,
)
{
    let (weapon, mag) = hand;
    if !mag.reloading
    {
        if !(can_reload(inv, weapon, mag) && (wants || mag.current <= 0))
        { return; }
        mag.reloading = true;
        state.reload_left = weapon.reload_time;
    }

    state.reload_left -= dt;
    // Loop: with a short reload_time several rounds can go in during one long frame.
    while mag.reloading && state.reload_left <= 0.0
    {
        reload(inv, weapon, mag);
        // Ends: each pass moves a round or stops, as can_reload implies room and reserve.
        if weapon.reload_per_round && can_reload(inv, weapon, mag)
        { state.reload_left += weapon.reload_time; }
        else
        {
            mag.reloading = false;
            state.reload_left = 0.0;
        }
    }
}

#[derive(Default)]
pub struct InventorySystem;

impl System for InventorySystem
{
    // One-shot presses, read every frame like the other key presses.
    fn update(&mut self, r: &mut Registry, dt: f32)
    {
        for e in r.entities_with::<Inventory>()
        {
            if !r.has::<Weapon>(e) || !r.has::<Magazine>(e) || !r.has::<WeaponState>(e)
            { continue; }
            let slot = SLOT_KEYS
                .iter()
                .position(|&k| input::is_key_pressed(r, e, k as i32));
            let wants_reload = input::is_key_pressed(r, e, KeyboardKey::KEY_R as i32);
            let mag = *r.get_untracked::<Magazine>(e);
            if slot.is_none() && !wants_reload && !mag.reloading && mag.current > 0
            { continue; }

            // Work on copies and write back only what changed: `get` marks a component
            // for replication. WeaponState is not replicated, so it is edited in place.
            let inv0     = r.get_untracked::<Inventory>(e).clone();
            let weapon0  = *r.get_untracked::<Weapon>(e);
            let mut inv  = inv0.clone();
            let mut hand = (weapon0, mag);
            {
                let state = r.get::<WeaponState>(e);
                if let Some(s) = slot
                { switch_weapon(&mut inv, &mut hand, state, s); }
                tick_reload(&mut inv, &mut hand, state, dt, wants_reload);
            }
            if inv != inv0
            { *r.get::<Inventory>(e) = inv; }
            if hand.0 != weapon0
            { *r.get::<Weapon>(e) = hand.0; }
            if hand.1 != mag
            { *r.get::<Magazine>(e) = hand.1; }
        }
    }
}

#[cfg(test)]
mod tests
{
    use super::*;
    use crate::components::AmmoType;
    use crate::prefabs::weapons::{give_weapon, weapon_profile};

    fn loadout(first: AmmoType, second: AmmoType) -> (Inventory, (Weapon, Magazine))
    {
        let mut inv = Inventory::default();
        give_weapon(&mut inv, first);
        give_weapon(&mut inv, second);
        let hand = inv.slots[0].unwrap();
        (inv, hand)
    }

    #[test]
    fn switch_keeps_each_weapon_magazine()
    {
        let (mut inv, mut hand) = loadout(AmmoType::Rifle, AmmoType::Pistol);
        let mut state = WeaponState
        {
            burst_left: 2,
            ..Default::default()
        };
        hand.1.current = 5;

        assert!(switch_weapon(&mut inv, &mut hand, &mut state, 1));
        assert_eq!(hand.0.ammo_type, AmmoType::Pistol);
        assert_eq!(inv.active_slot, 1);
        assert_eq!(inv.slots[0].unwrap().1.current, 5);
        assert_eq!(state.burst_left, 0);

        assert!(switch_weapon(&mut inv, &mut hand, &mut state, 0));
        assert_eq!(hand.0.ammo_type, AmmoType::Rifle);
        assert_eq!(hand.1.current, 5);
    }

    #[test]
    fn switch_refuses_active_empty_or_missing_slot()
    {
        let (mut inv, mut hand) = loadout(AmmoType::Rifle, AmmoType::Pistol);
        let mut state = WeaponState::default();
        assert!(!switch_weapon(&mut inv, &mut hand, &mut state, 0));
        assert!(!switch_weapon(&mut inv, &mut hand, &mut state, 2));
        assert!(!switch_weapon(&mut inv, &mut hand, &mut state, 9));
        assert_eq!(inv.active_slot, 0);
    }

    #[test]
    fn reload_waits_reload_time_then_fills()
    {
        let (mut inv, mut hand) = loadout(AmmoType::Rifle, AmmoType::Pistol);
        let mut state = WeaponState::default();
        inv.reserve[AmmoType::Rifle as usize] = 90;
        hand.1.current = 10;

        // Rifle: 2 s for the whole magazine.
        tick_reload(&mut inv, &mut hand, &mut state, 0.5, true);
        assert!(hand.1.reloading, "R starts the reload");
        tick_reload(&mut inv, &mut hand, &mut state, 1.0, false);
        assert_eq!(hand.1.current, 10, "not done yet");
        tick_reload(&mut inv, &mut hand, &mut state, 0.5, false);
        assert_eq!(hand.1.current, 30);
        assert!(!hand.1.reloading);

        tick_reload(&mut inv, &mut hand, &mut state, 0.1, true);
        assert!(!hand.1.reloading, "full magazine");
    }

    #[test]
    fn shotgun_reloads_one_shell_at_a_time()
    {
        let (mut inv, mut hand) = loadout(AmmoType::Shotgun, AmmoType::Pistol);
        let mut state = WeaponState::default();
        inv.reserve[AmmoType::Shotgun as usize] = 3;
        hand.1.current = 0;

        // 0.5 s per shell, starts automatically on the empty magazine.
        tick_reload(&mut inv, &mut hand, &mut state, 0.25, false);
        assert_eq!(hand.1.current, 0);
        tick_reload(&mut inv, &mut hand, &mut state, 0.25, false);
        assert_eq!(hand.1.current, 1);
        assert!(hand.1.reloading, "goes on with the next shell");
        tick_reload(&mut inv, &mut hand, &mut state, 0.5, false);
        assert_eq!(hand.1.current, 2);
        tick_reload(&mut inv, &mut hand, &mut state, 0.5, false);
        assert_eq!(hand.1.current, 3);
        assert!(!hand.1.reloading, "reserve empty: stops");
        assert_eq!(inv.reserve[AmmoType::Shotgun as usize], 0);
    }

    #[test]
    fn empty_magazine_reloads_automatically_unless_reserve_empty()
    {
        let (mut inv, mut hand) = loadout(AmmoType::Rifle, AmmoType::Pistol);
        let mut state = WeaponState::default();
        hand.1.current = 0;
        tick_reload(&mut inv, &mut hand, &mut state, 0.1, false);
        assert!(!hand.1.reloading, "no reserve");
        inv.reserve[AmmoType::Rifle as usize] = 5;
        tick_reload(&mut inv, &mut hand, &mut state, 0.1, false);
        assert!(hand.1.reloading);
    }

    #[test]
    fn switching_cancels_reload()
    {
        let (mut inv, mut hand) = loadout(AmmoType::Rifle, AmmoType::Pistol);
        let mut state = WeaponState::default();
        inv.reserve[AmmoType::Rifle as usize] = 90;
        hand.1.current = 10;
        tick_reload(&mut inv, &mut hand, &mut state, 0.1, true);
        assert!(switch_weapon(&mut inv, &mut hand, &mut state, 1));
        assert!(switch_weapon(&mut inv, &mut hand, &mut state, 0));
        assert!(!hand.1.reloading);
        assert_eq!(hand.1.current, 10);
        assert_eq!(inv.reserve[AmmoType::Rifle as usize], 90);
    }

    #[test]
    fn reload_takes_from_matching_reserve_only()
    {
        let mut inv = Inventory::default();
        let (rifle, mut mag) = weapon_profile(AmmoType::Rifle);
        inv.reserve[AmmoType::Rifle as usize] = 10;
        inv.reserve[AmmoType::Pistol as usize] = 50;
        mag.current = 25;

        assert!(reload(&mut inv, &rifle, &mut mag));
        assert_eq!(mag.current, 30);
        assert_eq!(inv.reserve[AmmoType::Rifle as usize], 5);
        assert_eq!(inv.reserve[AmmoType::Pistol as usize], 50);

        assert!(!reload(&mut inv, &rifle, &mut mag), "full magazine");
        mag.current = 0;
        assert!(reload(&mut inv, &rifle, &mut mag));
        assert_eq!(mag.current, 5, "reserve runs out");
        mag.current = 0;
        assert!(!reload(&mut inv, &rifle, &mut mag), "empty reserve");
    }
}
