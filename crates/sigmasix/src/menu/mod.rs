//! Loading screen, main menu, server list and key settings. The screens are YAML
//! (`assets/ui/*.yml`, editable in tools/ui-editor); this module only reads their actions.

pub mod servers;

use nbnetv2::Endpoint;
use raylib::ffi;
use sigma_ui::Screen;
use sigma_yaml::Node;

use crate::core::keybinds::{self, ACTIONS};
use servers::{Servers, Status};

const SETTINGS: &str = "user/settings.yml";
/// The loading screen stays at least this long (seconds), so it can be read.
const MIN_LOADING: f64 = 1.5;
/// Server rows per page in `multiplayer.yml`.
const ROWS: usize = 5;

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
    settings:  Screen,
    page:      Page,
    servers:   Servers,
    selected:  Option<usize>,
    list_page: usize,
    rebinding: Option<usize>,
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
        let settings = Screen::new("assets/ui/settings.yml");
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
            settings,
            page: Page::Main,
            servers,
            selected: None,
            list_page: 0,
            rebinding: None,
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
                Page::Settings => self.settings(esc),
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
            { self.selected = Some(self.list_page * ROWS + r); }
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

    fn settings(&mut self, esc: bool)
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
        {
            self.page = Page::Main;
            return;
        }

        let s = &mut self.settings;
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

        frame(s);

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
            self.page = Page::Main;
        }
    }
}
