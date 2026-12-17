//! Weapon profiles: one weapon per ammo type, with its stats and a full magazine.

use crate::components::{AmmoType, Inventory, Magazine, Weapon};

/// Stats and full magazine of the weapon that fires `ammo_type`.
pub fn weapon_profile(ammo_type: AmmoType) -> (Weapon, Magazine)
{
    let (weapon, capacity) = match ammo_type
    {
        // Semi-automatic: one shot per burst.
        AmmoType::Pistol => (
            Weapon
            {
                ammo_type,
                damage: 10,
                range: 600.0,
                fire_rate: 4.0,
                burst_delay: 0.25,
                reload_time: 1.0,
                burst_size: 1,
                ..Weapon::default()
            },
            12,
        ),
        // Bursts of 4 fast shots.
        AmmoType::Rifle => (
            Weapon
            {
                ammo_type,
                damage: 10,
                range: 800.0,
                fire_rate: 15.0,
                burst_delay: 0.2,
                reload_time: 2.0,
                burst_size: 4,
                ..Weapon::default()
            },
            30,
        ),
        // 8 small pellets over a 30° cone, 6 damage each.
        AmmoType::Shotgun => (
            Weapon
            {
                ammo_type,
                damage: 6,
                pellets: 8,
                spread: 30.0,
                projectile_size: 4.0,
                range: 300.0,
                fire_rate: 1.0,
                burst_delay: 0.9,
                // Per shell: a full reload of 6 takes 3 s.
                reload_time: 0.5,
                reload_per_round: true,
                burst_size: 1,
                ..Weapon::default()
            },
            6,
        ),
    };
    let magazine = Magazine
    {
        current: capacity,
        max: capacity,
        reloading: false,
    };
    (weapon, magazine)
}

/// Puts the `ammo_type` weapon in the first empty slot; returns that slot, or None if full.
pub fn give_weapon(inventory: &mut Inventory, ammo_type: AmmoType) -> Option<usize>
{
    let slot = inventory.slots.iter().position(Option::is_none)?;
    inventory.slots[slot] = Some(weapon_profile(ammo_type));
    Some(slot)
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn profile_matches_ammo_type_and_is_full()
    {
        for t in [AmmoType::Pistol, AmmoType::Rifle, AmmoType::Shotgun]
        {
            let (w, m) = weapon_profile(t);
            assert_eq!(w.ammo_type, t);
            assert!(m.max > 0 && m.current == m.max);
            assert!(w.fire_rate > 0.0 && w.burst_size > 0);
        }
    }

    #[test]
    fn give_weapon_fills_slots_then_refuses()
    {
        let mut inv = Inventory::default();
        assert_eq!(give_weapon(&mut inv, AmmoType::Rifle), Some(0));
        assert_eq!(give_weapon(&mut inv, AmmoType::Pistol), Some(1));
        assert_eq!(give_weapon(&mut inv, AmmoType::Shotgun), Some(2));
        assert_eq!(give_weapon(&mut inv, AmmoType::Pistol), None);
        assert_eq!(inv.slots[1].unwrap().0.ammo_type, AmmoType::Pistol);
    }
}
