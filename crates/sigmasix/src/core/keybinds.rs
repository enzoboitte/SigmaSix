//! Rebindable keys. Game code keeps asking for the *default* key of an action (`KEY_W`...);
//! [`physical_key`] turns it into the key the player chose. It is applied to local reads
//! (`core::input`) and to what a client sends (`net::capture`), so the server needs no change.

use std::cell::Cell;

use raylib::ffi::KeyboardKey as K;
use sigma_yaml::Node;

/// One rebindable action: settings-file name, label shown in the settings, default key.
pub struct Action
{
    pub name:    &'static str,
    pub label:   &'static str,
    pub default: K,
}

pub const ACTIONS: [Action; 10] = [
    Action { name: "MoveUp", label: "AVANCER", default: K::KEY_W },
    Action { name: "MoveDown", label: "RECULER", default: K::KEY_S },
    Action { name: "MoveLeft", label: "GAUCHE", default: K::KEY_A },
    Action { name: "MoveRight", label: "DROITE", default: K::KEY_D },
    Action { name: "Fire", label: "TIRER", default: K::KEY_SPACE },
    Action { name: "Reload", label: "RECHARGER", default: K::KEY_R },
    Action { name: "Slot1", label: "ARME 1", default: K::KEY_ONE },
    Action { name: "Slot2", label: "ARME 2", default: K::KEY_TWO },
    Action { name: "Slot3", label: "ARME 3", default: K::KEY_THREE },
    Action { name: "Pause", label: "PAUSE", default: K::KEY_P },
];

/// Index of the pause action in [`ACTIONS`].
pub const PAUSE: usize = 9;

fn defaults() -> [i32; ACTIONS.len()]
{ ACTIONS.map(|a| a.default as i32) }

thread_local! {
    static KEYS: Cell<[i32; ACTIONS.len()]> = Cell::new(defaults());
    static BLOCKED: Cell<bool> = const { Cell::new(false) };
}

/// While a menu is open over the game, action keys read as never pressed.
pub fn set_blocked(blocked: bool)
{ BLOCKED.set(blocked); }

/// Key currently bound to action `i` (index in [`ACTIONS`]).
pub fn key(i: usize) -> i32
{ KEYS.get()[i] }

/// Binds `key` to action `i`. An action already on that key takes the old key of `i` (swap),
/// so two actions never share a key.
pub fn set_key(i: usize, key: i32)
{
    let mut keys = KEYS.get();
    if let Some(other) = keys.iter().position(|&k| k == key)
    { keys[other] = keys[i]; }
    keys[i] = key;
    KEYS.set(keys);
}

pub fn reset()
{ KEYS.set(defaults()); }

/// Key to read for the game key `k`: the player's choice if `k` is the default key of an
/// action, else `k` itself.
pub fn physical_key(k: i32) -> i32
{
    match ACTIONS.iter().position(|a| a.default as i32 == k)
    {
        Some(_) if BLOCKED.get() => 0, // KEY_NULL: never down
        Some(i) => key(i),
        None => k,
    }
}

/// Reads `Keys:` (action name -> raylib key code) of a settings file; unknown or missing
/// actions keep their default.
pub fn load(doc: &Node)
{
    reset();
    let keys = doc.get("Keys");
    for (i, a) in ACTIONS.iter().enumerate()
    {
        let code = keys.get(a.name).as_int_or(-1);
        if code > 0
        { set_key(i, code as i32); }
    }
}

/// `Keys:` section for the settings file.
pub fn to_node() -> Node
{
    let mut keys = Node::map();
    for (i, a) in ACTIONS.iter().enumerate()
    { *keys.entry(a.name) = key(i).into(); }
    keys
}

/// Name of a raylib key code, as shown in the settings.
pub fn key_name(code: i32) -> String
{
    let named = match code
    {
        32 => "ESPACE",
        39 => "'",
        44 => ",",
        45 => "-",
        46 => ".",
        47 => "/",
        59 => ";",
        61 => "=",
        91 => "[",
        92 => "\\",
        93 => "]",
        96 => "`",
        256 => "ECHAP",
        257 => "ENTREE",
        258 => "TAB",
        259 => "RETOUR",
        260 => "INSER",
        261 => "SUPPR",
        262 => "DROITE",
        263 => "GAUCHE",
        264 => "BAS",
        265 => "HAUT",
        340 => "MAJ G",
        341 => "CTRL G",
        342 => "ALT G",
        344 => "MAJ D",
        345 => "CTRL D",
        346 => "ALT D",
        _ => "",
    };
    match code
    {
        _ if !named.is_empty() => named.to_string(),
        48..=57 | 65..=90 => char::from(code as u8).to_string(),
        290..=301 => format!("F{}", code - 289),
        320..=329 => format!("PAVE {}", code - 320),
        _ => format!("TOUCHE {code}"),
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn rebinding_maps_default_keys_and_swaps_conflicts()
    {
        reset();
        let (w, space) = (K::KEY_W as i32, K::KEY_SPACE as i32);
        assert_eq!(physical_key(w), w);
        assert_eq!(physical_key(K::KEY_H as i32), K::KEY_H as i32, "not an action");
        assert_eq!(ACTIONS[PAUSE].name, "Pause");
        set_blocked(true);
        assert_eq!(physical_key(w), 0, "menu open: action keys never down");
        assert_eq!(physical_key(K::KEY_H as i32), K::KEY_H as i32);
        set_blocked(false);

        set_key(0, K::KEY_Z as i32);
        assert_eq!(physical_key(w), K::KEY_Z as i32);

        // Fire takes Z: MoveUp gets Fire's old key (Space) instead of sharing Z.
        set_key(4, K::KEY_Z as i32);
        assert_eq!(physical_key(space), K::KEY_Z as i32);
        assert_eq!(physical_key(w), space);

        let saved = to_node();
        reset();
        assert_eq!(physical_key(w), w);
        let mut doc = Node::map();
        *doc.entry("Keys") = saved;
        load(&doc);
        assert_eq!(physical_key(space), K::KEY_Z as i32);
        reset();
    }

    #[test]
    fn key_names()
    {
        assert_eq!(key_name(K::KEY_W as i32), "W");
        assert_eq!(key_name(K::KEY_SPACE as i32), "ESPACE");
        assert_eq!(key_name(K::KEY_F5 as i32), "F5");
        assert_eq!(key_name(K::KEY_ONE as i32), "1");
    }
}
