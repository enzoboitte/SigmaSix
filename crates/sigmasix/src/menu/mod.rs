//! Loading screen, main menu, server list and key settings. The screens are YAML
//! (`assets/ui/*.yml`, editable in tools/ui-editor); this module only reads their actions.

pub mod servers;

use nbnetv2::Endpoint;
use raylib::ffi;
use sigma_ecs::Registry;
use sigma_ui::Screen;
use sigma_yaml::Node;

use crate::components::{stage, MatchInfo, MatchPlayer};
use crate::core::keybinds::{self, ACTIONS};
use crate::net::local_player;
use crate::End;
use servers::{Servers, Status};

const SETTINGS: &str = "user/settings.yml";
/// The loading screen stays at least this long (seconds), so it can be read.
const MIN_LOADING: f64 = 1.5;
/// Server rows per page in `multiplayer.yml`.
const ROWS: usize = 5;
/// Max seconds between the two clicks of a double click.
const DOUBLE_CLICK: f64 = 0.4;

pub enum Choice
{
    Campaign,
    Join(Endpoint),
    Quit,
}

#[derive(PartialEq)]
enum Page
{
    Main,
    Multiplayer,
    Settings,
}

pub fn load_settings()
{
    if let Ok(doc) = sigma_yaml::load_file(SETTINGS)
    { keybinds::load(&doc); }
}

fn save_settings()
{
    let mut doc = Node::map();
    *doc.entry("Keys") = keybinds::to_node();
    if let Err(e) = std::fs::create_dir_all("user")
        .map_err(|e| e.to_string())
        .and_then(|_| sigma_yaml::save_file(SETTINGS, &doc, false))
    { eprintln!("[menu] {e}"); }
}

fn now() -> f64
{ unsafe { ffi::GetTime() } }

fn frame(screen: &mut Screen)
{
    unsafe {
        ffi::BeginDrawing();
        ffi::ClearBackground(ffi::Color { r: 12, g: 12, b: 12, a: 255 });
    }
    screen.draw();
    unsafe { ffi::EndDrawing() };
}

pub struct Menu
{
    main:      Screen,
    multi:     Screen,
    keys:      KeySettings,
    page:      Page,
    servers:   Servers,
    selected:  Option<usize>,
    list_page: usize,
    /// Row index and time of the last click on a server, to detect a double click.
    last_click: Option<(usize, f64)>,
}

impl Menu
{
    /// Loading screen: loads the settings and the menus, the bar follows the real steps.
    pub fn boot() -> Self
    {
        let mut screen = Screen::new("assets/ui/loading.yml");
        let start      = now();
        let mut step   = |p: f32, text: &str| {
            screen.set_value("bar", p);
            screen.set_text("status", text);
            frame(&mut screen);
        };

        step(0.1, "PARAMETRES");
        load_settings();
        step(0.3, "MENUS");
        let main     = Screen::new("assets/ui/main_menu.yml");
        let multi    = Screen::new("assets/ui/multiplayer.yml");
        let keys     = KeySettings::new();
        step(0.6, "SERVEURS");
        let servers = Servers::load();
        while now() - start < MIN_LOADING && !unsafe { ffi::WindowShouldClose() }
        {
            let p = 0.6 + 0.4 * ((now() - start) / MIN_LOADING) as f32;
            step(p.min(1.0), "PRET");
        }

        Self
        {
            main,
            multi,
            keys,
            page: Page::Main,
            servers,
            selected: None,
            list_page: 0,
            last_click: None,
        }
    }

    /// Shows the menus until the player picks something.
    pub fn run(&mut self) -> Choice
    {
        self.page = Page::Main;
        unsafe { ffi::ShowCursor() };
        loop
        {
            if unsafe { ffi::WindowShouldClose() }
            { return Choice::Quit; }
            let esc = unsafe { ffi::IsKeyPressed(ffi::KeyboardKey::KEY_ESCAPE as i32) };
            match self.page
            {
                Page::Main =>
                {
                    frame(&mut self.main);
                    let m = &self.main;
                    if m.triggered("Campaign")
                    { return Choice::Campaign; }
                    if m.triggered("Quit")
                    { return Choice::Quit; }
                    if m.triggered("Multiplayer")
                    {
                        self.page = Page::Multiplayer;
                        self.servers.refresh();
                    }
                    if m.triggered("Settings")
                    { self.page = Page::Settings; }
                }
                Page::Multiplayer =>
                {
                    if let Some(choice) = self.multiplayer(esc)
                    { return choice; }
                }
                Page::Settings =>
                {
                    unsafe {
                        ffi::BeginDrawing();
                        ffi::ClearBackground(ffi::Color { r: 12, g: 12, b: 12, a: 255 });
                    }
                    let back = self.keys.draw(esc);
                    unsafe { ffi::EndDrawing() };
                    if back
                    { self.page = Page::Main; }
                }
            }
        }
    }

    fn multiplayer(&mut self, esc: bool) -> Option<Choice>
    {
        self.servers.update(now());
        let count = self.servers.list.len();
        let pages = count.div_ceil(ROWS).max(1);
        self.list_page = self.list_page.min(pages - 1);

        let s = &mut self.multi;
        for r in 0..ROWS
        {
            let i = self.list_page * ROWS + r;
            let Some(sv) = self.servers.list.get(i)
            else
            {
                s.set_visible(&format!("row{r}"), false);
                continue;
            };
            let status = match sv.status
            {
                Status::Unknown => "...".to_string(),
                Status::Offline => "HORS LIGNE".to_string(),
                Status::Online { players, max, ms } => format!("{players}/{max}  {ms} MS"),
            };
            s.set_text(&format!("name{r}"), &sv.name);
            s.set_text(&format!("addr{r}"), &sv.address);
            s.set_text(&format!("status{r}"), &status);
            if let Some(row) = s.find(&format!("row{r}"))
            {
                row.visible = true;
                row.tint = if self.selected == Some(i)
                { ffi::Color { r: 255, g: 210, b: 120, a: 255 } }
                else
                { ffi::Color { r: 255, g: 255, b: 255, a: 255 } };
            }
        }
        s.set_text("page", &format!("{} / {pages}", self.list_page + 1));
        for id in ["join", "delete"]
        {
            if let Some(b) = s.find(id)
            { b.enabled = self.selected.is_some(); }
        }

        frame(s);

        for r in 0..ROWS
        {
            if s.triggered(&format!("Select{r}"))
            {
                let i = self.list_page * ROWS + r;
                // Double click on the same server: join it.
                if self.last_click.is_some_and(|(j, t)| j == i && now() - t < DOUBLE_CLICK)
                {
                    if let Some(sv) = self.servers.list.get(i)
                    { return Some(Choice::Join(sv.endpoint)); }
                }
                self.last_click = Some((i, now()));
                self.selected = Some(i);
            }
        }
        if s.triggered("PrevPage")
        { self.list_page = self.list_page.saturating_sub(1); }
        if s.triggered("NextPage")
        { self.list_page += 1; }
        if s.triggered("Refresh")
        { self.servers.refresh(); }
        if s.triggered("Add")
        {
            let (name, addr) = (s.text("new_name"), s.text("new_addr"));
            match self.servers.add(&name, &addr)
            {
                Ok(()) =>
                {
                    s.set_text("new_name", "");
                    s.set_text("new_addr", "");
                    s.set_text("error", "");
                }
                Err(e) => s.set_text("error", &e),
            }
        }
        if s.triggered("Delete")
        {
            if let Some(i) = self.selected.take()
            { self.servers.remove(i); }
        }
        if s.triggered("Join")
        {
            if let Some(sv) = self.selected.and_then(|i| self.servers.list.get(i))
            { return Some(Choice::Join(sv.endpoint)); }
        }
        if esc || s.triggered("Back")
        {
            self.selected = None;
            self.page = Page::Main;
        }
        None
    }
}

/// Key settings screen (`settings.yml`), shared by the main menu and the pause menu.
pub struct KeySettings
{
    screen:    Screen,
    rebinding: Option<usize>,
}

impl KeySettings
{
    pub fn new() -> Self
    {
        Self
        {
            screen:    Screen::new("assets/ui/settings.yml"),
            rebinding: None,
        }
    }

    /// Draws the screen (inside BeginDrawing) and handles it; true when the player goes back.
    pub fn draw(&mut self, esc: bool) -> bool
    {
        // Key waited for: read before drawing so the click that started it is not a key.
        if let Some(i) = self.rebinding
        {
            let key = unsafe { ffi::GetKeyPressed() };
            if esc
            { self.rebinding = None; }
            else if key > 0
            {
                keybinds::set_key(i, key);
                save_settings();
                self.rebinding = None;
            }
        }
        else if esc
        { return true; }

        let s = &mut self.screen;
        for (i, a) in ACTIONS.iter().enumerate()
        {
            s.set_text(&format!("action{i}"), a.label);
            let key = if self.rebinding == Some(i)
            { "...".to_string() }
            else
            { keybinds::key_name(keybinds::key(i)) };
            s.set_text(&format!("key{i}"), &key);
        }
        s.set_text(
            "hint",
            if self.rebinding.is_some()
            { "APPUIE SUR UNE TOUCHE (ECHAP : ANNULER)" }
            else
            { "CLIQUE SUR UNE TOUCHE POUR LA CHANGER" },
        );

        s.draw();

        for i in 0..ACTIONS.len()
        {
            if s.triggered(&format!("Rebind{i}"))
            {
                // Forget keys pressed before the click.
                while unsafe { ffi::GetKeyPressed() } != 0
                {}
                self.rebinding = Some(i);
            }
        }
        if s.triggered("Defaults")
        {
            keybinds::reset();
            save_settings();
            self.rebinding = None;
        }
        if s.triggered("Back")
        {
            self.rebinding = None;
            return true;
        }
        false
    }
}

/// In-game Esc menu (`pause_menu.yml`): resume, key settings, leave the game/server.
pub struct PauseMenu
{
    screen:    Screen,
    keys:      KeySettings,
    keys_open: bool,
    esc:       bool,
    pub open:  bool,
}

impl PauseMenu
{
    pub fn new(quit_label: &str) -> Self
    {
        let mut screen = Screen::new("assets/ui/pause_menu.yml");
        screen.set_text("quit", quit_label);
        keybinds::set_blocked(false);
        Self
        {
            screen,
            keys: KeySettings::new(),
            keys_open: false,
            esc: false,
            open: false,
        }
    }

    /// Once per frame, before the game reads its inputs: Esc or the pause key opens/closes it.
    pub fn input(&mut self)
    {
        let esc  = unsafe { ffi::IsKeyPressed(ffi::KeyboardKey::KEY_ESCAPE as i32) };
        let key  = unsafe { ffi::IsKeyPressed(keybinds::key(keybinds::PAUSE)) };
        self.esc = esc && self.keys_open;
        if !self.keys_open && (esc || key)
        { self.open = !self.open; }
        // The game (and what a client sends) ignores its keys while the menu is open.
        keybinds::set_blocked(self.open);
    }

    /// Draws over the game (inside BeginDrawing); true when the player leaves the game.
    pub fn draw(&mut self) -> bool
    {
        if !self.open
        { return false; }
        if self.keys_open
        {
            if self.keys.draw(self.esc)
            { self.keys_open = false; }
            return false;
        }
        self.screen.draw();
        if self.screen.triggered("Resume")
        { self.open = false; }
        if self.screen.triggered("Settings")
        { self.keys_open = true; }
        self.screen.triggered("Quit")
    }
}

impl Drop for PauseMenu
{
    fn drop(&mut self)
    { keybinds::set_blocked(false); }
}

/// What a Blueprint match shows the local player.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View
{
    /// No Blueprint match, or playing in it.
    Game,
    /// Waiting room: no scene, the players and the countdown.
    Lobby,
    /// The match is over: victory or defeat, Replay / Main menu.
    Result,
    /// Spectator ("ghost") on the map, waiting for the next match.
    Spectator,
}

/// Picks the view from the replicated match. `replayed`: "Replay" was clicked on the
/// result screen, which then gives way to the spectator view.
fn view_of(info: Option<&MatchInfo>, me: Option<MatchPlayer>, replayed: bool) -> View
{
    let Some(info) = info
    else
    { return View::Game; };
    match info.stage
    {
        stage::LOBBY => View::Lobby,
        stage::FINISHED if !replayed && !me.is_some_and(|m| m.spectator) => View::Result,
        _ if me.is_some_and(|m| m.ghost) => View::Spectator,
        _ => View::Game,
    }
}

/// Waiting room, result and spectator screens of a Blueprint match.
pub struct MatchScreens
{
    lobby:     Screen,
    result:    Screen,
    spectator: Screen,
    pub view:  View,
    replayed:  bool,
}

impl MatchScreens
{
    pub fn new() -> Self
    {
        Self
        {
            lobby:     Screen::new("assets/ui/lobby.yml"),
            result:    Screen::new("assets/ui/result.yml"),
            spectator: Screen::new("assets/ui/spectator.yml"),
            view:      View::Game,
            replayed:  false,
        }
    }

    /// Once per frame, before the game reads its inputs.
    pub fn input(&mut self, r: &Registry) -> View
    {
        let info = r
            .entities_with::<MatchInfo>()
            .first()
            .and_then(|&e| r.try_get_untracked::<MatchInfo>(e).map(|i| i.clone()));
        let me = local_player(r).and_then(|e| r.try_get_untracked::<MatchPlayer>(e).map(|m| *m));
        // A new match (back to the waiting room) forgets the last "Replay".
        if info.as_ref().is_some_and(|i| i.stage == stage::LOBBY)
        { self.replayed = false; }
        self.view = view_of(info.as_ref(), me, self.replayed);
        let info = info.unwrap_or_default();
        match self.view
        {
            View::Lobby =>
            {
                let n = info.players.len();
                let status = if info.countdown > 0
                { format!("DEBUT DANS {} S", info.countdown) }
                else
                { format!("EN ATTENTE DE JOUEURS ({n}/{})", info.min_players) };
                self.lobby.set_text("status", &status);
                self.lobby
                    .set_text("count", &format!("{n} JOUEUR{}", if n > 1 { "S" } else { "" }));
                for i in 0..16
                {
                    let name = info.players.get(i).map_or("", String::as_str);
                    self.lobby.set_text(&format!("player{i}"), name);
                }
            }
            View::Result =>
            {
                let won = me.is_some_and(|m| m.won);
                self.result.set_image(
                    "title",
                    if won
                    { "logo/victoire.png" }
                    else
                    { "logo/defaite.png" },
                );
                let winner = if info.winner.is_empty()
                { "PARTIE TERMINEE".to_string() }
                else
                { format!("GAGNANT : {}", info.winner) };
                self.result.set_text("winner", &winner);
            }
            View::Spectator =>
            {
                let message = if info.stage == stage::FINISHED
                { "PARTIE TERMINEE - EN ATTENTE DE LA PROCHAINE PARTIE" }
                else
                { "PARTIE EN COURS - EN ATTENTE DE LA PROCHAINE PARTIE" };
                self.spectator.set_text("message", message);
            }
            View::Game =>
            {}
        }
        // No scene to play in the waiting room, nothing left to play on the result screen.
        if matches!(self.view, View::Lobby | View::Result)
        { keybinds::set_blocked(true); }
        self.view
    }

    /// Draws over the game (inside BeginDrawing); where the player leaves to, if anywhere.
    pub fn draw(&mut self) -> Option<End>
    {
        match self.view
        {
            View::Lobby =>
            {
                self.lobby.draw();
                self.lobby.triggered("Quit").then_some(End::Menu)
            }
            View::Result =>
            {
                self.result.draw();
                if self.result.triggered("Replay")
                { self.replayed = true; }
                self.result.triggered("Menu").then_some(End::Menu)
            }
            View::Spectator =>
            {
                self.spectator.draw();
                None
            }
            View::Game => None,
        }
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn views_follow_the_match()
    {
        let at = |stage| MatchInfo { stage, ..Default::default() };
        let player = Some(MatchPlayer { ghost: false, won: true, spectator: false });
        let ghost = Some(MatchPlayer { ghost: true, won: false, spectator: false });
        let watcher = Some(MatchPlayer { ghost: true, won: false, spectator: true });
        assert_eq!(view_of(None, player, false), View::Game, "no Blueprint rules");
        assert_eq!(view_of(Some(&at(stage::LOBBY)), ghost, true), View::Lobby);
        assert_eq!(view_of(Some(&at(stage::PLAYING)), player, false), View::Game);
        assert_eq!(view_of(Some(&at(stage::PLAYING)), ghost, false), View::Spectator);
        assert_eq!(view_of(Some(&at(stage::FINISHED)), ghost, false), View::Result);
        assert_eq!(view_of(Some(&at(stage::FINISHED)), ghost, true), View::Spectator, "after Replay");
        assert_eq!(view_of(Some(&at(stage::FINISHED)), watcher, false), View::Spectator, "did not play");
    }
}
