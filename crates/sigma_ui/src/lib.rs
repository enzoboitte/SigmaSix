//! `sigma_ui` — Rust port of the SigmaSix `libs/ui` C++ library: raygui screens described in YAML.
//!
//! ```ignore
//! use std::{cell::Cell, rc::Rc};
//! use sigma_ui::{load_styles, Screen};
//!
//! load_styles("assets/ui/styles.yml").ok();
//! let mut pause = Screen::new("assets/ui/pause_menu.yml");
//! pause.set_value("volume", 0.8);
//! pause.visible = false;
//!
//! // Callbacks are `FnMut(&mut Element)` and own what they capture. To change state outside the
//! // screen (quit flag, hiding the screen itself...), share it with `Rc<Cell<_>>`:
//! let quit = Rc::new(Cell::new(false));
//! let resume = Rc::new(Cell::new(false));
//! let volume = Rc::new(Cell::new(0.8f32));
//! let (q, r, v) = (quit.clone(), resume.clone(), volume.clone());
//! pause
//!     .on("Resume", move |_| r.set(true))
//!     .on("Quit", move |_| q.set(true))
//!     .on("VolumeChanged", move |e| v.set(e.value));
//!
//! // in the loop, between BeginDrawing() and EndDrawing():
//! pause.draw();
//! if resume.take() { pause.visible = false; }   // a callback cannot borrow `pause` itself
//! if quit.get() { /* leave the loop */ }
//! // Without callbacks: `pause.triggered("Quit")` is true for the frame where the action fired.
//! ```
//!
//! Difference with the C++ build: the C++ injects a rounded-rectangle hook into `raygui.h`; the
//! raygui bundled in `raylib-sys` has no such hook, so `Radius` is emulated for `Button` only.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ffi::CString;
use std::ops::RangeBounds;
use std::os::raw::c_char;
use std::ptr;

use raylib::ffi;
pub use raylib::ffi::{Color, Rectangle, Texture2D, Vector2};
use sigma_yaml::Node;

const MAX_CONTROLS: i32   = 16;
const MAX_PROPS_BASE: i32 = 16;
const WHITE: Color        = Color
{
    r: 255,
    g: 255,
    b: 255,
    a: 255,
};

const DEFAULT: i32        = ffi::GuiControl::DEFAULT as i32;
const LABEL: i32          = ffi::GuiControl::LABEL as i32;
const BUTTON: i32         = ffi::GuiControl::BUTTON as i32;
const TOGGLE: i32         = ffi::GuiControl::TOGGLE as i32;
const TEXT_SIZE: i32      = ffi::GuiDefaultProperty::TEXT_SIZE as i32;
const TEXT_ALIGNMENT: i32 = ffi::GuiControlProperty::TEXT_ALIGNMENT as i32;
const BORDER_WIDTH: i32   = ffi::GuiControlProperty::BORDER_WIDTH as i32;
const STATE_DISABLED: i32 = ffi::GuiState::STATE_DISABLED as i32;
const STATE_FOCUSED: i32  = ffi::GuiState::STATE_FOCUSED as i32;
const STATE_PRESSED: i32  = ffi::GuiState::STATE_PRESSED as i32;
const MOUSE_LEFT: i32     = ffi::MouseButton::MOUSE_BUTTON_LEFT as i32;

const ANCHORS: [&str; 9] = [
    "TopLeft",
    "Top",
    "TopRight",
    "Left",
    "Center",
    "Right",
    "BottomLeft",
    "Bottom",
    "BottomRight",
];

/// raygui style: per-state colours, border, padding... plus SigmaUi extensions.
#[derive(Debug, Clone, Default)]
pub struct Style
{
    pub props:     Vec<(i32, i32)>,
    pub text_size: i32,
    pub radius:    f32,
    pub file:      String,
    pub font:      String,
}

#[derive(Debug, Clone)]
pub struct Element
{
    pub r#type:     String,
    pub id:         String,
    pub text:       String,
    pub action:     String,
    pub style:      String,
    pub image:      String,
    pub tooltip:    String,
    pub items:      Vec<String>,
    pub pos:        Vector2,
    pub size:       Vector2,
    pub anchor:     i32,
    pub value:      f32,
    pub min:        f32,
    pub max:        f32,
    pub visible:    bool,
    pub enabled:    bool,
    pub closable:   bool,
    pub show_value: bool,
    pub edit:       bool,
    pub tint:       Color,
    /// Image: side the image grows from as `value` goes from `min` to `max` (`Fill:` Left, Right,
    /// Top or Bottom); empty = always drawn whole. Makes bars out of images.
    pub fill:       String,
    /// Image: 9-slice borders `[left, top, right, bottom]` in image pixels (`Slice:`): corners
    /// keep their size (× UI scale), edges and centre stretch. Frames of any size from one image.
    pub slice:      Option<[f32; 4]>,
    /// Image: covers its whole parent, centred, keeping its proportions (`Cover: true`);
    /// for backgrounds without black bars whatever the window shape.
    pub cover:      bool,
    /// Draw order among siblings (`Z:`, default 0): higher = drawn later, on top.
    pub z:          i32,
    /// Tilemap: size of one tile in the tileset (`Image`), in pixels.
    pub tile_size:  Vector2,
    /// Tilemap: number of columns and rows stored in `tiles` (deduced from "Tiles:").
    pub grid:       (usize, usize),
    /// Tilemap: tileset index of each cell, row-major; -1 = empty.
    pub tiles:      Vec<i32>,
    /// NUL-terminated edit buffer (TextBox only).
    pub buffer:     Vec<u8>,
    pub bounds:     Rectangle,
    pub children:   Vec<Element>,
    /// Game components attached in the editor (`Components:`): map name -> map of field values.
    pub components: Node,
    /// Name of the prefab this element was created from (`Prefab:`), empty otherwise.
    pub prefab:     String,
}

impl Default for Element
{
    fn default() -> Self
    {
        Self
        {
            r#type:     String::new(),
            id:         String::new(),
            text:       String::new(),
            action:     String::new(),
            style:      String::new(),
            image:      String::new(),
            tooltip:    String::new(),
            items:      Vec::new(),
            pos:        Vector2 { x: 0.0, y: 0.0 },
            size:       Vector2 { x: 0.0, y: 0.0 },
            anchor:     0,
            value:      0.0,
            min:        0.0,
            max:        100.0,
            visible:    true,
            enabled:    true,
            closable:   true,
            show_value: false,
            edit:       false,
            tile_size:  Vector2 { x: 16.0, y: 16.0 },
            grid:       (0, 0),
            tiles:      Vec::new(),
            tint:       WHITE,
            fill:       String::new(),
            slice:      None,
            cover:      false,
            z:          0,
            buffer:     Vec::new(),
            bounds:     Rectangle
            {
                x:      0.0,
                y:      0.0,
                width:  0.0,
                height: 0.0,
            },
            children:   Vec::new(),
            components: Node::default(),
            prefab:     String::new(),
        }
    }
}

impl Element
{
    /// Fields of the component `name` attached in the `.yml`, e.g. `e.component("Health")?.get("Max").as_int()`.
    pub fn component(&self, name: &str) -> Option<&Node>
    { self.components.find(name) }

    pub fn has_component(&self, name: &str) -> bool
    { self.components.has(name) }

    fn set_buffer(&mut self, t: &str)
    {
        if self.buffer.is_empty()
        { return; }
        self.buffer.fill(0);
        let n = t.len().min(self.buffer.len() - 1);
        self.buffer[..n].copy_from_slice(&t.as_bytes()[..n]);
    }

    fn buffer_text(&self) -> String
    {
        let end = self
            .buffer
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(self.buffer.len());
        String::from_utf8_lossy(&self.buffer[..end]).into_owned()
    }
}

pub type Handler = Box<dyn FnMut(&mut Element)>;

// ---------------------------------------------------------------------------------------------
// Global state (raygui's style is global too)

struct Globals
{
    styles:       HashMap<String, Style>,
    theme_radius: [f32; MAX_CONTROLS as usize],
    style_radius: f32,
    text_size:    i32,
    font:         Option<ffi::Font>,
    fonts:        HashMap<String, ffi::Font>, // police des styles nommés, par chemin
    radius:       f32,
}

thread_local! {
    static G: RefCell<Globals> = RefCell::new(Globals {
        styles: HashMap::new(),
        theme_radius: {
            let mut r = [-1.0; MAX_CONTROLS as usize];
            r[0]      = 0.0;
            r
        },
        style_radius: -1.0,
        text_size: 10,
        font: None,
        fonts: HashMap::new(),
        radius: 0.0,
    });
}

fn cstr(s: &str) -> CString
{ CString::new(s.replace('\0', "")).unwrap_or_default() }

fn opt_ptr(s: &Option<CString>) -> *const c_char
{ s.as_ref().map_or(ptr::null(), |c| c.as_ptr()) }

fn warn(msg: &str)
{
    let fmt = cstr("%s");
    let m   = cstr(msg);
    unsafe {
        ffi::TraceLog(
            ffi::TraceLogLevel::LOG_WARNING as i32,
            fmt.as_ptr(),
            m.as_ptr(),
        )
    };
}

fn dir_of(path: &str) -> String
{
    path.rfind(['/', '\\'])
        .map_or(String::new(), |i| path[..=i].to_string())
}

fn vec2(n: &Node, def: Vector2) -> Vector2
{
    let v = n.as_floats();
    if v.len() >= 2
    { Vector2 { x: v[0], y: v[1] } }
    else
    { def }
}

fn color(n: &Node) -> u32
{
    let mut s = n.as_string();
    if s.is_empty()
    { return 0; }
    if s.starts_with('#')
    { s.remove(0); }
    if s.len() == 6
    { s.push_str("ff"); }
    u32::from_str_radix(&s, 16).unwrap_or(0)
}

fn control(t: &str) -> i32
{
    use ffi::GuiControl::*;
    let c = match t
    {
        "Default" => DEFAULT,
        "Label" => LABEL,
        "Button" | "LabelButton" => BUTTON,
        "Toggle" | "ToggleGroup" => TOGGLE,
        "CheckBox" => CHECKBOX,
        "ComboBox" => COMBOBOX,
        "Dropdown" => DROPDOWNBOX,
        "TextBox" => TEXTBOX,
        "ValueBox" | "Spinner" => VALUEBOX,
        "Slider" | "SliderBar" => SLIDER,
        "ProgressBar" => PROGRESSBAR,
        "StatusBar" => STATUSBAR,
        "ScrollBar" => SCROLLBAR,
        "ListView" => LISTVIEW,
        _ => return -1,
    };
    c as i32
}

fn property(key: &str) -> i32
{
    use ffi::GuiControlProperty::*;
    use ffi::GuiDefaultProperty::*;
    match key
    {
        "BorderWidth" => return BORDER_WIDTH as i32,
        "TextPadding" => return TEXT_PADDING as i32,
        "Align" => return TEXT_ALIGNMENT as i32,
        "TextSpacing" => return TEXT_SPACING as i32,
        "LineColor" => return LINE_COLOR as i32,
        "BackgroundColor" => return BACKGROUND_COLOR as i32,
        "TextLineSpacing" => return TEXT_LINE_SPACING as i32,
        _ =>
        {}
    }
    for (st, state) in ["", "Focused", "Pressed", "Disabled"].iter().enumerate()
    {
        for (p, part) in ["Border", "Base", "Text"].iter().enumerate()
        {
            if key == format!("{part}Color{state}")
            { return (p + 3 * st) as i32; }
        }
    }
    -1
}

fn parse_style(n: &Node) -> Style
{
    let mut s = Style
    {
        radius: -1.0,
        ..Default::default()
    };
    if !n.is_map()
    { return s; }
    for (key, v) in n.keys().iter().zip(n.items())
    {
        match key.as_str()
        {
            "TextSize" => s.text_size = v.as_int() as i32,
            "Radius" => s.radius = v.as_float(),
            "File" => s.file = v.as_string(),
            "Font" => s.font = v.as_string(),
            _ =>
            {
                let p = property(key);
                if p < 0
                { continue; }
                let value = if key.contains("Color")
                { color(v) as i32 }
                else if p == TEXT_ALIGNMENT
                {
                    match v.as_string().as_str()
                    {
                        "Left" => 0,
                        "Right" => 2,
                        "Center" => 1,
                        _ => v.as_int_or(1) as i32,
                    }
                }
                else
                { v.as_int() as i32 };
                s.props.push((p, value));
            }
        }
    }
    s
}

// `dir` prefixes `Font` paths (relative to the .yml that declares the style).
fn read_styles(styles: &Node, dir: &str)
{
    if !styles.is_map()
    { return; }
    let parsed: Vec<(String, Style)> = styles
        .keys()
        .iter()
        .zip(styles.items())
        .map(|(k, v)| {
            let mut s = parse_style(v);
            if !s.font.is_empty()
            { s.font = format!("{dir}{}", s.font); }
            (k.clone(), s)
        })
        .collect();
    G.with(|g| g.borrow_mut().styles.extend(parsed));
}

// Font of a named style, loaded once (rasterised at twice the text size for sharp scaling).
fn style_font(path: &str, size: i32) -> Option<ffi::Font>
{
    if let Some(f) = G.with(|g| g.borrow().fonts.get(path).copied())
    { return (f.texture.id != 0).then_some(f); }
    let c = cstr(path);
    let f = unsafe { ffi::LoadFontEx(c.as_ptr(), size.max(16) * 2, ptr::null_mut(), 0) };
    if f.texture.id == 0
    { warn(&format!("UI: police introuvable '{path}'")); }
    G.with(|g| g.borrow_mut().fonts.insert(path.to_string(), f));
    (f.texture.id != 0).then_some(f)
}

/// Applies a style for the duration of a draw (children included), then restores raygui's state.
struct StyleScope
{
    text_size:    i32,
    style_radius: f32,
    radius:       f32,
    saved:        Vec<(i32, i32, i32)>,
    font:         Option<ffi::Font>, // police à restaurer
}

impl StyleScope
{
    fn new(e: &Element, scale: f32) -> Self
    {
        let (style, prev) = G.with(|g| {
            let g = g.borrow();
            (
                g.styles.get(&e.style).cloned(),
                (g.text_size, g.style_radius, g.radius),
            )
        });
        let mut scope = Self
        {
            text_size:    prev.0,
            style_radius: prev.1,
            radius:       prev.2,
            saved:        Vec::new(),
            font:         None,
        };
        let c         = control(&e.r#type).max(0);
        let text_size = G.with(|g| {
            let mut g = g.borrow_mut();
            if let Some(s) = &style
            {
                if s.text_size != 0
                { g.text_size = s.text_size; }
                if s.radius >= 0.0
                { g.style_radius = s.radius; }
            }
            let r = if g.style_radius >= 0.0
            { g.style_radius }
            else if g.theme_radius[c as usize] >= 0.0
            { g.theme_radius[c as usize] }
            else
            { g.theme_radius[DEFAULT as usize] };
            g.radius = scale * r;
            g.text_size
        });
        scope.set(DEFAULT, TEXT_SIZE, (text_size as f32 * scale + 0.5) as i32);
        if let Some(s) = &style
        {
            for &(p, v) in &s.props
            { scope.set(if p >= MAX_PROPS_BASE { DEFAULT } else { c }, p, v); }
            if let Some(f) = (!s.font.is_empty())
                .then(|| style_font(&s.font, text_size))
                .flatten()
            {
                unsafe {
                    scope.font = Some(ffi::GuiGetFont());
                    ffi::GuiSetFont(f);
                }
            }
        }
        scope
    }

    // DEFAULT propagates to every control: save each one to restore the theme intact.
    fn set(&mut self, c: i32, p: i32, v: i32)
    {
        unsafe {
            if c == DEFAULT && p < MAX_PROPS_BASE
            {
                for k in 1..MAX_CONTROLS
                { self.saved.push((k, p, ffi::GuiGetStyle(k, p))); }
            }
            self.saved.push((c, p, ffi::GuiGetStyle(c, p)));
            ffi::GuiSetStyle(c, p, v);
        }
    }
}

impl Drop for StyleScope
{
    fn drop(&mut self)
    {
        G.with(|g| {
            let mut g      = g.borrow_mut();
            g.text_size    = self.text_size;
            g.style_radius = self.style_radius;
            g.radius       = self.radius;
        });
        for &(c, p, v) in self.saved.iter().rev()
        { unsafe { ffi::GuiSetStyle(c, p, v) }; }
        if let Some(f) = self.font
        { unsafe { ffi::GuiSetFont(f) }; }
    }
}

// Elements that capture the mouse and hide what is below; texts, images and decorative frames let it through.
fn blocks_mouse(e: &Element) -> bool
{
    !matches!(
        e.r#type.as_str(),
        "Container"
            | "GroupBox"
            | "Line"
            | "Label"
            | "Image"
            | "Tilemap"
            | "StatusBar"
            | "ProgressBar"
    )
}

// Last element drawn under the mouse = topmost one (Dropdowns are drawn last, hence the 2nd pass).
// Elements are identified by address; it is only compared, never dereferenced.
fn hit_test(e: &Element, mouse: Vector2, dropdowns: bool, hit: &mut usize)
{
    if !e.visible
    { return; }
    if (e.r#type == "Dropdown") == dropdowns
        && blocks_mouse(e)
        && unsafe { ffi::CheckCollisionPointRec(mouse, e.bounds) }
    { *hit = e as *const Element as usize; }
    for c in &e.children
    { hit_test(c, mouse, dropdowns, hit); }
}

fn element_at<'a>(root: &'a Element, path: &[usize]) -> Option<&'a Element>
{ path.iter().try_fold(root, |e, &i| e.children.get(i)) }

fn element_at_mut<'a>(root: &'a mut Element, path: &[usize]) -> Option<&'a mut Element>
{ path.iter().try_fold(root, |e, &i| e.children.get_mut(i)) }

// ---------------------------------------------------------------------------------------------
// Public API

/// Applies "Theme:" (global raygui design per component). `dir` prefixes `File`/`Font` paths.
pub fn apply_theme(theme: &Node, dir: &str)
{
    let apply = |name: &str, node: &Node| {
        let c = control(name);
        if c < 0
        { return warn(&format!("UI: composant de thème inconnu '{name}'")); }
        let s = parse_style(node);
        unsafe {
            if !s.file.is_empty()
            {
                let f = cstr(&format!("{dir}{}", s.file));
                ffi::GuiLoadStyle(f.as_ptr());
            }
            for &(p, v) in &s.props
            { ffi::GuiSetStyle(if p >= MAX_PROPS_BASE { DEFAULT } else { c }, p, v); }
            if s.text_size != 0
            { ffi::GuiSetStyle(DEFAULT, TEXT_SIZE, s.text_size); }
        }
        if s.radius >= 0.0
        { G.with(|g| g.borrow_mut().theme_radius[c as usize] = s.radius); }
        if !s.font.is_empty()
        {
            let old = G.with(|g| g.borrow_mut().font.take());
            unsafe {
                if let Some(f) = old
                {
                    if f.texture.id != 0
                    { ffi::UnloadFont(f); }
                }
                let path = cstr(&format!("{dir}{}", s.font));
                let font = ffi::LoadFontEx(
                    path.as_ptr(),
                    ffi::GuiGetStyle(DEFAULT, TEXT_SIZE) * 2,
                    ptr::null_mut(),
                    0,
                );
                ffi::GuiSetFont(font);
                G.with(|g| g.borrow_mut().font = Some(font));
            }
        }
    };
    if theme.has("Default")
    { apply("Default", theme.get("Default")); }
    if theme.is_map()
    {
        for (k, v) in theme.keys().iter().zip(theme.items())
        {
            if k != "Default"
            { apply(k, v); }
        }
    }
}

/// Loads "Styles:" (named styles) and "Theme:" (global raygui design per component).
/// A file with neither key is read as a map of named styles.
pub fn load_styles(path: &str) -> Result<(), String>
{
    let doc = sigma_yaml::load_file(path)?;
    if doc.has("Theme")
    { apply_theme(doc.get("Theme"), &dir_of(path)); }
    if doc.has("Styles") || !doc.has("Theme")
    {
        read_styles(
            if doc.has("Styles")
            { doc.get("Styles") }
            else
            { &doc },
            &dir_of(path),
        );
    }
    Ok(())
}

struct Ctx<'a>
{
    textures: &'a HashMap<String, Texture2D>,
    handlers: &'a mut HashMap<String, Handler>,
    fired:    &'a mut HashSet<String>,
    late:     &'a mut Vec<Vec<usize>>,
    hit:      usize,
    path:     Vec<usize>,
}

impl Ctx<'_>
{
    fn fire(&mut self, e: &mut Element)
    {
        if e.action.is_empty()
        { return; }
        self.fired.insert(e.action.clone());
        if let Some(h) = self.handlers.get_mut(&e.action)
        { h(e); }
    }
}

pub struct Screen
{
    pub visible: bool,
    pub root:    Element,
    labels_only: bool,
    dir:         String,
    reference:   Vector2,
    offset:      Vector2,
    scale_mode:  i32,
    textures:    HashMap<String, Texture2D>,
    handlers:    HashMap<String, Handler>,
    fired:       HashSet<String>,
    late:        Vec<Vec<usize>>,
    hit:         usize, // only interactive element under the mouse (the topmost one)
}

impl Default for Screen
{
    fn default() -> Self
    {
        Self
        {
            visible:    true,
            root:       Element::default(),
            labels_only: false,
            dir:        String::new(),
            reference:  Vector2 { x: 0.0, y: 0.0 },
            offset:     Vector2 { x: 0.0, y: 0.0 },
            scale_mode: 0,
            textures:   HashMap::new(),
            handlers:   HashMap::new(),
            fired:      HashSet::new(),
            late:       Vec::new(),
            hit:        0,
        }
    }
}

impl Drop for Screen
{
    fn drop(&mut self)
    {
        for (_, t) in self.textures.drain()
        { unsafe { ffi::UnloadTexture(t) }; }
    }
}

impl Screen
{
    /// Loads a screen; on failure logs a raylib warning and returns an empty screen.
    /// Must be called after the window is created (textures are loaded).
    pub fn new(path: &str) -> Self
    {
        let mut s = Self::default();
        if let Err(e) = s.load(path)
        { warn(&format!("UI: {e}")); }
        s
    }

    pub fn load(&mut self, path: &str) -> Result<(), String>
    { self.load_inner(path, false) }

    /// Passive overlay: keep the original layout tree and named styles, but never
    /// apply a global theme, activate a control or draw a label until explicitly shown.
    pub fn label_overlay(path: &str) -> Result<Self, String>
    {
        let mut screen = Self::default();
        screen.load_inner(path, true)?;
        Ok(screen)
    }

    fn load_inner(&mut self, path: &str, labels_only: bool) -> Result<(), String>
    {
        self.load_doc(path, labels_only, sigma_yaml::load_file(path)?)
    }

    /// Passive network layout. Never resolve a remote path, theme, font, action or image.
    pub fn remote_labels(source: &str) -> Result<Self, String>
    {
        if source.len() > 262144
        {
            return Err("layout too large".into());
        }
        let input = sigma_yaml::parse(source).map_err(|e| e.to_string())?;
        if !input.is_map()
        {
            return Err("invalid screen".into());
        }
        let size = input["Screen"]["Size"].as_floats();
        if size
            .iter()
            .any(|v| !v.is_finite() || !(1.0..=1e6).contains(v))
        {
            return Err("invalid screen size".into());
        }
        fn element(n: &Node, ty: &str) -> Node
        {
            let mut out = Node::map();
            let label = n["Type"].as_string_or(ty) == "Label";
            out["Type"] = Node::from(if label { "Label" } else { "Container" });
            for key in ["Position", "Size", "Anchor", "Style", "Z", "Visible"]
            {
                if matches!(key, "Position" | "Size")
                    && n[key]
                        .as_floats()
                        .iter()
                        .any(|v| !v.is_finite() || v.abs() > 1e7)
                {
                    continue;
                }
                if n.has(key)
                {
                    out[key] = n[key].clone();
                }
            }
            if label
            {
                out["Id"] = n["Id"].clone();
            }
            let mut children = Node::sequence();
            for c in n["Children"].items()
            {
                children.push(element(c, ""));
            }
            out["Children"] = children;
            out
        }
        let mut doc = Node::map();
        doc["Screen"] = input["Screen"].clone();
        let mut styles = Node::map();
        for (i, key) in input["Styles"].keys().iter().enumerate()
        {
            if i >= 128
            {
                return Err("too many styles".into());
            }
            let src = &input["Styles"].items()[i];
            let mut style = Node::map();
            for k in [
                "TextColor",
                "Align",
                "BorderWidth",
                "TextPadding",
                "TextSize",
                "TextSpacing",
            ]
            {
                if src.has(k)
                {
                    if k == "TextColor" || k == "Align"
                    {
                        style[k] = src[k].clone();
                    }
                    else
                    {
                        style[k] = Node::from(src[k].as_int().clamp(0, 256));
                    }
                }
            }
            *styles.entry(key) = style;
        }
        doc["Styles"] = styles;
        let mut elements = Node::sequence();
        for (key, n) in input.keys().iter().zip(input.items())
        {
            match key.as_str()
            {
                "Screen" | "Styles" | "Theme" => (),
                "Elements" =>
                {
                    for child in n.items()
                    {
                        elements.push(element(child, ""));
                    }
                }
                _ =>
                {
                    elements.push(element(n, key));
                }
            }
        }
        doc["Elements"] = elements;
        let mut screen = Self::default();
        G.with(|g| {
            g.borrow_mut()
                .styles
                .retain(|name, _| !name.starts_with("@blueprint::"))
        });
        screen.load_doc("@blueprint", true, doc)?;
        Ok(screen)
    }

    fn load_doc(&mut self, path: &str, labels_only: bool, doc: Node) -> Result<(), String>
    {
        self.labels_only = labels_only;
        self.dir = dir_of(path);
        self.root = Element
        {
            r#type: "Container".into(),
            ..Default::default()
        };
        self.hit = 0;
        self.late.clear();
        if !doc.is_map()
        { return Ok(()); }
        for (key, node) in doc.keys().iter().zip(doc.items())
        {
            match key.as_str()
            {
                "Theme" if labels_only => {}
                "Styles" if labels_only =>
                {
                    // Scope declarations so that a server overlay cannot restyle the HUD.
                    let mut scoped = Node::map();
                    for (name, style) in node.keys().iter().zip(node.items())
                    { *scoped.entry(&format!("{path}::{name}")) = style.clone(); }
                    read_styles(&scoped, &self.dir);
                }
                "Styles" => read_styles(node, &self.dir),
                "Theme" => apply_theme(node, &self.dir),
                "Screen" =>
                {
                    self.reference = vec2(node.get("Size"), Vector2 { x: 0.0, y: 0.0 });
                    self.scale_mode = match node.get("Scale").as_string().as_str()
                    {
                        "Fit" => 1,
                        "Expand" => 2,
                        _ => 0,
                    };
                }
                "Elements" =>
                {
                    for child in node.items()
                    {
                        let e = self.parse_element(child, "");
                        self.root.children.push(e);
                    }
                    self.root.children.sort_by_key(|c| c.z);
                }
                _ =>
                {
                    let e = self.parse_element(node, key);
                    self.root.children.push(e);
                }
            }
        }
        if labels_only
        {
            fn prepare(e: &mut Element, path: &str, styles: &Node)
            {
                if e.r#type == "Label"
                { e.visible = false; }
                if styles.has(&e.style)
                { e.style = format!("{path}::{}", e.style); }
                for child in &mut e.children
                { prepare(child, path, styles); }
            }
            prepare(&mut self.root, path, doc.get("Styles"));
        }
        Ok(())
    }

    fn parse_element(&mut self, n: &Node, ty: &str) -> Element
    {
        let mut e = Element
        {
            r#type: n.get("Type").as_string_or(ty),
            id: n.get("Id").as_string(),
            text: n.get("Text").as_string_or(&n.get("Title").as_string()),
            action: n.get("Action").as_string(),
            style: n.get("Style").as_string(),
            tooltip: n.get("Tooltip").as_string(),
            items: n.get("Items").as_strings(),
            pos: vec2(n.get("Position"), Vector2 { x: 0.0, y: 0.0 }),
            size: vec2(n.get("Size"), Vector2 { x: 0.0, y: 0.0 }),
            min: n.get("Min").as_float_or(0.0),
            max: n.get("Max").as_float_or(100.0),
            value: n
                .get("Value")
                .as_float_or(if n.get("Checked").as_bool() { 1.0 } else { 0.0 }),
            visible: n.get("Visible").as_bool_or(true),
            enabled: n.get("Enabled").as_bool_or(true),
            closable: n.get("Closable").as_bool_or(true),
            show_value: n.get("ShowValue").as_bool(),
            fill: n.get("Fill").as_string(),
            slice: <[f32; 4]>::try_from(n.get("Slice").as_floats()).ok(),
            cover: n.get("Cover").as_bool(),
            z: n.get("Z").as_int_or(0) as i32,
            components: n.get("Components").clone(),
            prefab: n.get("Prefab").as_string(),
            ..Default::default()
        };
        let anchor = n.get("Anchor").as_string_or("TopLeft");
        e.anchor = (ANCHORS
            .iter()
            .position(|a| *a == anchor)
            .unwrap_or(ANCHORS.len())
            % 9) as i32;
        let tint = color(n.get("Tint"));
        e.tint = if tint != 0
        { unsafe { ffi::GetColor(tint) } }
        else
        { WHITE };
        if self.labels_only && n.get("Children").size() == 0
        { return e; }
        if e.r#type == "TextBox"
        {
            e.buffer = vec![0; n.get("MaxLength").as_int_or(64).max(0) as usize + 1];
            let t    = e.text.clone();
            e.set_buffer(&t);
        }
        if e.r#type == "Tilemap"
        {
            e.tile_size = vec2(n.get("TileSize"), Vector2 { x: 16.0, y: 16.0 });
            (e.tiles, e.grid) = parse_tiles(&n.get("Tiles").as_strings());
        }
        e.image = n.get("Image").as_string();
        if (!self.labels_only || e.cover || e.size.x <= 0.0 || e.size.y <= 0.0)
            && !e.image.is_empty() && !self.textures.contains_key(&e.image)
        {
            let p   = cstr(&format!("{}{}", self.dir, e.image));
            let tex = unsafe { ffi::LoadTexture(p.as_ptr()) };
            self.textures.insert(e.image.clone(), tex);
        }
        for child in n.get("Children").items()
        {
            let c = self.parse_element(child, "");
            e.children.push(c);
        }
        // Stable: same Z keeps the file order.
        e.children.sort_by_key(|c| c.z);
        e
    }

    /// `Screen: Size` of the file (zero if none): the world size of a map.
    pub fn size(&self) -> Vector2
    { self.reference }

    /// Registers the callback of an action (replaces the previous one). Chainable.
    pub fn on(&mut self, action: &str, handler: impl FnMut(&mut Element) + 'static) -> &mut Self
    {
        self.handlers.insert(action.to_string(), Box::new(handler));
        self
    }

    /// True if `action` fired during the last `draw()`.
    pub fn triggered(&self, action: &str) -> bool
    { self.fired.contains(action) }

    pub fn find(&mut self, id: &str) -> Option<&mut Element>
    {
        fn search<'a>(e: &'a mut Element, id: &str) -> Option<&'a mut Element>
        {
            if e.id == id
            { return Some(e); }
            e.children.iter_mut().find_map(|c| search(c, id))
        }
        if id.is_empty()
        { None }
        else
        { search(&mut self.root, id) }
    }

    /// Every element (any depth, file order) carrying the component `name`.
    pub fn with_component(&self, name: &str) -> Vec<&Element>
    {
        fn walk<'a>(e: &'a Element, name: &str, out: &mut Vec<&'a Element>)
        {
            if e.has_component(name)
            { out.push(e); }
            e.children.iter().for_each(|c| walk(c, name, out));
        }
        let mut out = Vec::new();
        walk(&self.root, name, &mut out);
        out
    }

    pub fn value(&mut self, id: &str) -> f32
    { self.find(id).map_or(0.0, |e| e.value) }

    pub fn text(&mut self, id: &str) -> String
    { self.find(id).map_or_else(String::new, |e| e.text.clone()) }

    pub fn set_value(&mut self, id: &str, v: f32)
    {
        if let Some(e) = self.find(id)
        { e.value = v; }
    }

    pub fn set_text(&mut self, id: &str, t: &str)
    {
        if let Some(e) = self.find(id)
        {
            e.text = t.to_string();
            e.set_buffer(t);
        }
    }

    /// Replaces the image of `id` (path relative to the .yml, like `Image:`); loads it once.
    pub fn set_image(&mut self, id: &str, path: &str)
    {
        if !path.is_empty() && !self.textures.contains_key(path)
        {
            let p   = cstr(&format!("{}{}", self.dir, path));
            let tex = unsafe { ffi::LoadTexture(p.as_ptr()) };
            self.textures.insert(path.to_string(), tex);
        }
        if let Some(e) = self.find(id)
        { e.image = path.to_string(); }
    }

    pub fn set_visible(&mut self, id: &str, v: bool)
    {
        if let Some(e) = self.find(id)
        { e.visible = v; }
    }

    /// Draws the screen and fires actions. Call between BeginDrawing() and EndDrawing().
    pub fn draw(&mut self)
    {
        self.fired.clear();
        if !self.visible
        { return; }
        let (sw, sh)  = unsafe { (ffi::GetScreenWidth() as f32, ffi::GetScreenHeight() as f32) };
        let mut scale = 1.0;
        let mut area  = Rectangle
        {
            x:      0.0,
            y:      0.0,
            width:  sw,
            height: sh,
        };
        let mut offset = Vector2 { x: 0.0, y: 0.0 };
        let r          = self.reference;
        if self.scale_mode != 0 && r.x > 0.0 && r.y > 0.0
        {
            scale = (sw / r.x).min(sh / r.y);
            if self.scale_mode == 1
            {
                area = Rectangle
                {
                    x:      0.0,
                    y:      0.0,
                    width:  r.x,
                    height: r.y,
                };
                offset = Vector2
                {
                    x: (sw - r.x * scale) / 2.0,
                    y: (sh - r.y * scale) / 2.0,
                };
            }
            else
            {
                area = Rectangle
                {
                    x:      0.0,
                    y:      0.0,
                    width:  sw / scale,
                    height: sh / scale,
                };
            }
        }
        self.draw_area(area, scale, offset);
    }

    /// Draws the screen as a world layer (call inside a camera): the `Screen: Size` area is
    /// placed at `origin` with a fixed `scale`, whatever the window size.
    pub fn draw_world(&mut self, origin: Vector2, scale: f32)
    {
        self.fired.clear();
        if !self.visible
        { return; }
        let (sw, sh) = unsafe { (ffi::GetScreenWidth() as f32, ffi::GetScreenHeight() as f32) };
        let r        = self.reference;
        let has_size = r.x > 0.0 && r.y > 0.0;
        let area     = Rectangle
        {
            x:      0.0,
            y:      0.0,
            width:  if has_size { r.x } else { sw },
            height: if has_size { r.y } else { sh },
        };
        self.draw_area(area, scale, origin);
    }

    /// Like [`Self::draw_world`], but only the top-level elements whose `Z` is in `range`: lets the
    /// game interleave the map with its own drawings.
    pub fn draw_world_layers(&mut self, origin: Vector2, scale: f32, range: impl RangeBounds<i32>)
    {
        let shown: Vec<bool> = self.root.children.iter().map(|c| c.visible).collect();
        if !shown
            .iter()
            .zip(&self.root.children)
            .any(|(v, c)| *v && range.contains(&c.z))
        { return; }
        for c in &mut self.root.children
        { c.visible &= range.contains(&c.z); }
        self.draw_world(origin, scale);
        for (c, v) in self.root.children.iter_mut().zip(shown)
        { c.visible = v; }
    }

    fn draw_area(&mut self, area: Rectangle, scale: f32, offset: Vector2)
    {
        self.offset = offset;

        if self.labels_only
        {
            fn draw_labels(e: &Element, scale: f32)
            {
                if !e.visible
                { return; }
                let _style = StyleScope::new(e, scale);
                if e.r#type == "Label" && !e.text.is_empty()
                { unsafe { ffi::GuiLabel(e.bounds, cstr(&e.text).as_ptr()); } }
                for child in &e.children
                { draw_labels(child, scale); }
            }
            let ts = unsafe { ffi::GuiGetStyle(DEFAULT, TEXT_SIZE) };
            G.with(|g| g.borrow_mut().text_size = ts);
            layout(&mut self.root, area, scale, offset, &self.textures);
            draw_labels(&self.root, scale);
            return;
        }

        let dropdown_open = self
            .late
            .iter()
            .any(|p| element_at(&self.root, p).is_some_and(|e| e.edit));
        self.late.clear();
        unsafe {
            let ts = ffi::GuiGetStyle(DEFAULT, TEXT_SIZE);
            G.with(|g| g.borrow_mut().text_size = ts);
            ffi::GuiEnableTooltip();
            if dropdown_open
            { ffi::GuiLock(); }
        }
        layout(&mut self.root, area, scale, self.offset, &self.textures);
        // Frozen while the button is held: a drag (slider...) does not move to the hovered element.
        unsafe {
            if !ffi::IsMouseButtonDown(MOUSE_LEFT)
            {
                self.hit = 0;
                let m    = ffi::GetMousePosition();
                hit_test(&self.root, m, false, &mut self.hit);
                hit_test(&self.root, m, true, &mut self.hit);
            }
        }
        let mut ctx = Ctx
        {
            textures: &self.textures,
            handlers: &mut self.handlers,
            fired:    &mut self.fired,
            late:     &mut self.late,
            hit:      self.hit,
            path:     Vec::new(),
        };
        draw_element(&mut self.root, scale, &mut ctx);
        if dropdown_open
        { unsafe { ffi::GuiUnlock() }; }
        let late = ctx.late.clone();
        for path in &late
        {
            let Some(e) = element_at_mut(&mut self.root, path)
            else
            { continue; };
            let _style     = StyleScope::new(e, scale);
            let mut active = e.value as i32;
            let items      = cstr(&e.items.join(";"));
            unsafe {
                let covered = ctx.hit != e as *const Element as usize
                    && !e.edit
                    && !ffi::GuiIsLocked()
                    && ffi::CheckCollisionPointRec(ffi::GetMousePosition(), e.bounds);
                if covered
                { ffi::GuiLock(); }
                let toggled =
                    ffi::GuiDropdownBox(e.bounds, items.as_ptr(), &mut active, e.edit) != 0;
                if covered
                { ffi::GuiUnlock(); }
                if toggled
                {
                    e.edit = !e.edit;
                    if !e.edit && active != e.value as i32
                    {
                        e.value = active as f32;
                        ctx.fire(e);
                    }
                }
            }
        }
        unsafe { ffi::GuiSetTooltip(ptr::null()) };
    }
}

/// Size of an image of size `img` covering `area` (proportions kept, overflow cropped by the window).
fn cover_size(img: Vector2, area: Rectangle) -> Vector2
{
    if img.x <= 0.0 || img.y <= 0.0
    { return Vector2 { x: area.width, y: area.height }; }
    let k = (area.width / img.x).max(area.height / img.y);
    Vector2 { x: img.x * k, y: img.y * k }
}

fn layout(
    e: &mut Element,
    parent: Rectangle,
    scale: f32,
    offset: Vector2,
    textures: &HashMap<String, Texture2D>,
)
{
    // A Tilemap is a layer: it always covers its whole parent (the screen), whatever its size.
    if e.r#type == "Tilemap"
    {
        let r = parent;
        e.bounds = Rectangle
        {
            x:      offset.x + r.x * scale,
            y:      offset.y + r.y * scale,
            width:  r.width * scale,
            height: r.height * scale,
        };
        return;
    }
    let mut size = e.size;
    if size.x <= 0.0 || size.y <= 0.0
    {
        let (style_ts, style_font_path) = G.with(|g| {
            g.borrow()
                .styles
                .get(&e.style)
                .map_or((0, String::new()), |s| (s.text_size, s.font.clone()))
        });
        let text_size = unsafe { ffi::GuiGetStyle(DEFAULT, TEXT_SIZE) }.max(style_ts);
        size = match e.r#type.as_str()
        {
            "Container" | "Window" | "Panel" => Vector2
            {
                x: parent.width,
                y: parent.height,
            },
            "Label" =>
            {
                let t    = cstr(&e.text);
                let font = (!style_font_path.is_empty())
                    .then(|| style_font(&style_font_path, text_size))
                    .flatten();
                let font    = font.unwrap_or_else(|| unsafe { ffi::GuiGetFont() });
                let spacing = unsafe { ffi::GuiGetStyle(DEFAULT, ffi::GuiDefaultProperty::TEXT_SPACING as i32) } as f32;
                let w =
                    unsafe { ffi::MeasureTextEx(font, t.as_ptr(), text_size as f32, spacing) }.x;
                Vector2
                {
                    x: w + 8.0,
                    y: text_size as f32 + 8.0,
                }
            }
            "CheckBox" => Vector2 { x: 20.0, y: 20.0 },
            "Image" if textures.contains_key(&e.image) =>
            {
                let t = &textures[&e.image];
                Vector2
                {
                    x: t.width as f32,
                    y: t.height as f32,
                }
            }
            _ => Vector2 { x: 120.0, y: 30.0 },
        };
    }
    let (mut ax, mut ay) = ((e.anchor % 3) as f32 / 2.0, (e.anchor / 3) as f32 / 2.0);
    if let Some(t) = textures.get(&e.image).filter(|_| e.cover)
    {
        size = cover_size(Vector2 { x: t.width as f32, y: t.height as f32 }, parent);
        (ax, ay) = (0.5, 0.5);
    }
    let r = Rectangle
    {
        x:      parent.x + parent.width * ax - size.x * ax + e.pos.x,
        y:      parent.y + parent.height * ay - size.y * ay + e.pos.y,
        width:  size.x,
        height: size.y,
    };
    e.bounds = Rectangle
    {
        x:      offset.x + r.x * scale,
        y:      offset.y + r.y * scale,
        width:  r.width * scale,
        height: r.height * scale,
    };
    for c in &mut e.children
    { layout(c, r, scale, offset, textures); }
}

// Emulates the C++ rounded-rectangle hook for buttons: draws the rounded frame, then the raygui
// button with transparent border/base colours so only its text is drawn on top.
unsafe fn rounded_button(b: Rectangle, text: *const c_char) -> bool
{
    let radius = G.with(|g| g.borrow().radius);
    let side   = b.width.min(b.height);
    if radius <= 0.0 || side <= 0.0
    { return ffi::GuiButton(b, text) != 0; }
    let mut state = ffi::GuiGetState();
    if state != STATE_DISABLED
        && !ffi::GuiIsLocked()
        && ffi::CheckCollisionPointRec(ffi::GetMousePosition(), b)
    {
        state = if ffi::IsMouseButtonDown(MOUSE_LEFT)
        { STATE_PRESSED }
        else
        { STATE_FOCUSED };
    }
    let roundness    = (2.0 * radius / side).min(1.0);
    let border       = ffi::GuiGetStyle(BUTTON, BORDER_WIDTH);
    let border_color = ffi::GetColor(ffi::GuiGetStyle(BUTTON, 3 * state) as u32);
    let base_color   = ffi::GetColor(ffi::GuiGetStyle(BUTTON, 1 + 3 * state) as u32);
    if base_color.a != 0
    { ffi::DrawRectangleRounded(b, roundness, 8, base_color); }
    if border > 0 && border_color.a != 0
    { ffi::DrawRectangleRoundedLinesEx(b, roundness, 8, border as f32, border_color); }
    let saved: Vec<(i32, i32)> = (0..4)
        .flat_map(|s| [3 * s, 1 + 3 * s])
        .map(|p| (p, ffi::GuiGetStyle(BUTTON, p)))
        .collect();
    for &(p, _) in &saved
    { ffi::GuiSetStyle(BUTTON, p, 0); }
    let clicked = ffi::GuiButton(b, text) != 0;
    for &(p, v) in &saved
    { ffi::GuiSetStyle(BUTTON, p, v); }
    clicked
}

// 3×3 (source, destination) pieces of a 9-slice: borders (image pixels) scaled by `scale`,
// clamped so opposite borders never overlap in a box smaller than them.
fn nine_slice(src: Rectangle, dst: Rectangle, borders: [f32; 4], scale: f32) -> Vec<(Rectangle, Rectangle)>
{
    let [l, t, r, b] = borders.map(|v| v.max(0.0));
    let fit = |a: f32, c: f32, room: f32| {
        let k = if a + c > room && a + c > 0.0 { room / (a + c) } else { 1.0 };
        (a * k, c * k)
    };
    let (dl, dr) = fit(l * scale, r * scale, dst.width);
    let (dt, db) = fit(t * scale, b * scale, dst.height);
    let xs = [(src.x, l, dst.x, dl), (src.x + l, src.width - l - r, dst.x + dl, dst.width - dl - dr), (src.x + src.width - r, r, dst.x + dst.width - dr, dr)];
    let ys = [(src.y, t, dst.y, dt), (src.y + t, src.height - t - b, dst.y + dt, dst.height - dt - db), (src.y + src.height - b, b, dst.y + dst.height - db, db)];
    let mut out = Vec::with_capacity(9);
    for &(sy, sh, dy, dh) in &ys
    {
        for &(sx, sw, dx, dw) in &xs
        {
            if sw > 0.0 && sh > 0.0 && dw > 0.0 && dh > 0.0
            {
                out.push((
                    Rectangle { x: sx, y: sy, width: sw, height: sh },
                    Rectangle { x: dx, y: dy, width: dw, height: dh },
                ));
            }
        }
    }
    out
}

// Part of the image (`src`) and of its box (`dst`) shown at fill ratio `p`, growing from `from`.
fn fill_rects(src: Rectangle, dst: Rectangle, from: &str, p: f32) -> (Rectangle, Rectangle)
{
    if !matches!(from, "Left" | "Right" | "Top" | "Bottom")
    { return (src, dst); }
    let (mut s, mut d) = (src, dst);
    if from == "Left" || from == "Right"
    {
        s.width *= p;
        d.width *= p;
        if from == "Right"
        {
            s.x += src.width - s.width;
            d.x += dst.width - d.width;
        }
    }
    else
    {
        s.height *= p;
        d.height *= p;
        if from == "Bottom"
        {
            s.y += src.height - s.height;
            d.y += dst.height - d.height;
        }
    }
    (s, d)
}

// "Tiles:" rows of space-separated tileset indices, "." (or any non-number) = empty cell.
// Returns the cells row-major and (columns, rows); short rows are padded with empty cells.
fn parse_tiles(rows: &[String]) -> (Vec<i32>, (usize, usize))
{
    let rows: Vec<Vec<i32>> = rows
        .iter()
        .map(|r| {
            r.split_whitespace()
                .map(|c| c.parse::<i32>().ok().filter(|&i| i >= 0).unwrap_or(-1))
                .collect()
        })
        .collect();
    let cols  = rows.iter().map(Vec::len).max().unwrap_or(0);
    let tiles = rows
        .iter()
        .flat_map(|r| (0..cols).map(move |x| r.get(x).copied().unwrap_or(-1)))
        .collect();
    (tiles, (cols, rows.len()))
}

// Cells keep their tile size (× UI scale) from the layer's top-left corner: a bigger screen shows
// more cells, a smaller one crops them.
unsafe fn draw_tilemap(e: &Element, tx: &Texture2D, scale: f32)
{
    let (cols, rows) = e.grid;
    let (tw, th)     = (e.tile_size.x, e.tile_size.y);
    let per_row      = (tx.width as f32 / tw).floor() as i32;
    if cols == 0 || rows == 0 || tw <= 0.0 || th <= 0.0 || per_row <= 0
    { return; }
    let b              = e.bounds;
    let (cw, ch)       = (tw * scale, th * scale);
    let (vis_c, vis_r) = (
        ((b.width / cw).ceil() as usize).min(cols),
        ((b.height / ch).ceil() as usize).min(rows),
    );
    for y in 0..vis_r
    {
        for x in 0..vis_c
        {
            let tile = e.tiles[y * cols + x];
            if tile < 0
            { continue; }
            let src = Rectangle
            {
                x:      (tile % per_row) as f32 * tw,
                y:      (tile / per_row) as f32 * th,
                width:  tw,
                height: th,
            };
            let dst = Rectangle
            {
                x:      b.x + x as f32 * cw,
                y:      b.y + y as f32 * ch,
                width:  cw,
                height: ch,
            };
            ffi::DrawTexturePro(*tx, src, dst, Vector2 { x: 0.0, y: 0.0 }, 0.0, e.tint);
        }
    }
}

fn draw_element(e: &mut Element, scale: f32, ctx: &mut Ctx)
{
    if !e.visible
    { return; }
    let prev_state = unsafe { ffi::GuiGetState() };
    if !e.enabled
    { unsafe { ffi::GuiSetState(STATE_DISABLED) }; }
    let tooltip = (!e.tooltip.is_empty()).then(|| cstr(&e.tooltip));
    unsafe { ffi::GuiSetTooltip(opt_ptr(&tooltip)) };

    {
        let _style = StyleScope::new(e, scale);
        let b      = e.bounds;
        let text_c = (!e.text.is_empty()).then(|| cstr(&e.text));
        let text   = opt_ptr(&text_c);
        let t      = e.r#type.clone();
        let me     = e as *const Element as usize;
        unsafe {
            // Covered by an element above: drawn normally but without hover nor click.
            let covered = ctx.hit != me
                && !e.edit
                && !ffi::GuiIsLocked()
                && ffi::CheckCollisionPointRec(ffi::GetMousePosition(), b);
            if covered
            { ffi::GuiLock(); }
            let mut v  = e.value;
            let mut iv = v as i32;
            let mut bv = v != 0.0;

            if t == "Tilemap"
            {
                if let Some(tx) = ctx.textures.get(&e.image)
                { draw_tilemap(e, tx, scale); }
            }
            else if let Some(tx) = ctx.textures.get(&e.image)
            {
                let hover = t == "Button"
                    && ffi::GuiGetState() != STATE_DISABLED
                    && !ffi::GuiIsLocked()
                    && ffi::CheckCollisionPointRec(ffi::GetMousePosition(), b);
                let tint = if hover
                {
                    ffi::ColorBrightness(
                        e.tint,
                        if ffi::IsMouseButtonDown(MOUSE_LEFT)
                        { -0.25 }
                        else
                        { 0.15 },
                    )
                }
                else
                { e.tint };
                let src = Rectangle
                {
                    x:      0.0,
                    y:      0.0,
                    width:  tx.width as f32,
                    height: tx.height as f32,
                };
                let disabled = ffi::GuiGetState() == STATE_DISABLED;
                let tint     = if disabled
                { ffi::ColorBrightness(tint, -0.5) }
                else
                { tint };
                let (src, dst) = if let Some(borders) = e.slice
                {
                    for (s, d) in nine_slice(src, b, borders, scale)
                    { ffi::DrawTexturePro(*tx, s, d, Vector2 { x: 0.0, y: 0.0 }, 0.0, tint); }
                    (src, Rectangle { width: 0.0, ..b })
                }
                else if e.fill.is_empty()
                { (src, b) }
                else
                {
                    let span = e.max - e.min;
                    let p    = if span != 0.0
                    { ((e.value - e.min) / span).clamp(0.0, 1.0) }
                    else
                    { 1.0 };
                    fill_rects(src, b, &e.fill, p)
                };
                if dst.width > 0.0 && dst.height > 0.0
                { ffi::DrawTexturePro(*tx, src, dst, Vector2 { x: 0.0, y: 0.0 }, 0.0, tint); }
                if !text.is_null() && t == "Button"
                {
                    // Text in the Button theme colour of its visual state (hover, click...),
                    // drawn by GuiLabel which reads the Label colour of the current raygui state.
                    let look = if disabled
                    { STATE_DISABLED }
                    else if hover && ffi::IsMouseButtonDown(MOUSE_LEFT)
                    { STATE_PRESSED }
                    else if hover
                    { STATE_FOCUSED }
                    else
                    { 0 };
                    let label_color = 2 + 3 * ffi::GuiGetState();
                    let saved_color = ffi::GuiGetStyle(LABEL, label_color);
                    let align       = ffi::GuiGetStyle(LABEL, TEXT_ALIGNMENT);
                    ffi::GuiSetStyle(LABEL, label_color, ffi::GuiGetStyle(BUTTON, 2 + 3 * look));
                    ffi::GuiSetStyle(
                        LABEL,
                        TEXT_ALIGNMENT,
                        ffi::GuiTextAlignment::TEXT_ALIGN_CENTER as i32,
                    );
                    ffi::GuiLabel(b, text);
                    ffi::GuiSetStyle(LABEL, TEXT_ALIGNMENT, align);
                    ffi::GuiSetStyle(LABEL, label_color, saved_color);
                }
                if hover && ffi::IsMouseButtonReleased(MOUSE_LEFT)
                { ctx.fire(e); }
            }
            else
            {
                match t.as_str()
                {
                    "Window" =>
                    {
                        if !e.closable
                        { ffi::GuiPanel(b, text); }
                        else if ffi::GuiWindowBox(b, text) != 0
                        {
                            e.visible = false;
                            ctx.fire(e);
                        }
                    }
                    "Panel" =>
                    { ffi::GuiPanel(b, text); }
                    "GroupBox" =>
                    { ffi::GuiGroupBox(b, text); }
                    "Line" =>
                    { ffi::GuiLine(b, text); }
                    "Label" =>
                    { ffi::GuiLabel(b, text); }
                    "StatusBar" =>
                    { ffi::GuiStatusBar(b, text); }
                    "Button" =>
                    {
                        if rounded_button(b, text)
                        { ctx.fire(e); }
                    }
                    "LabelButton" =>
                    {
                        if ffi::GuiLabelButton(b, text) != 0
                        { ctx.fire(e); }
                    }
                    "Toggle" =>
                    { ffi::GuiToggle(b, text, &mut bv); }
                    "CheckBox" =>
                    { ffi::GuiCheckBox(b, text, &mut bv); }
                    "ToggleGroup" | "ComboBox" =>
                    {
                        let items = cstr(&e.items.join(";"));
                        if t == "ComboBox"
                        { ffi::GuiComboBox(b, items.as_ptr(), &mut iv); }
                        else
                        {
                            let n   = e.items.len().max(1) as f32;
                            let pad = ffi::GuiGetStyle(
                                TOGGLE,
                                ffi::GuiToggleProperty::GROUP_PADDING as i32,
                            ) as f32;
                            let r = Rectangle
                            {
                                x:      b.x,
                                y:      b.y,
                                width:  (b.width - pad * (n - 1.0)) / n,
                                height: b.height,
                            };
                            ffi::GuiToggleGroup(r, items.as_ptr(), &mut iv);
                        }
                    }
                    "Dropdown" => ctx.late.push(ctx.path.clone()),
                    "TextBox" =>
                    {
                        if ffi::GuiTextBox(
                            b,
                            e.buffer.as_mut_ptr() as *mut c_char,
                            e.buffer.len() as i32,
                            e.edit,
                        ) != 0
                        {
                            e.edit = !e.edit;
                            if !e.edit
                            {
                                e.text = e.buffer_text();
                                ctx.fire(e);
                            }
                        }
                    }
                    "ValueBox" | "Spinner" =>
                    {
                        let f = if t == "Spinner"
                        { ffi::GuiSpinner }
                        else
                        { ffi::GuiValueBox };
                        if f(b, text, &mut iv, e.min as i32, e.max as i32, e.edit) != 0
                        { e.edit = !e.edit; }
                    }
                    "Slider" | "SliderBar" | "ProgressBar" =>
                    {
                        let right = e.show_value.then(|| cstr(&format!("{v:.0}")));
                        let f     = match t.as_str()
                        {
                            "Slider" => ffi::GuiSlider,
                            "SliderBar" => ffi::GuiSliderBar,
                            _ => ffi::GuiProgressBar,
                        };
                        f(b, text, opt_ptr(&right), &mut v, e.min, e.max);
                    }
                    _ =>
                    {}
                }
            }

            let nv = match t.as_str()
            {
                "Toggle" | "CheckBox" =>
                {
                    if bv
                    { 1.0 }
                    else
                    { 0.0 }
                }
                "ToggleGroup" | "ComboBox" | "ValueBox" | "Spinner" => iv as f32,
                _ => v,
            };
            if nv != e.value
            {
                e.value = nv;
                ctx.fire(e);
            }
            if covered
            { ffi::GuiUnlock(); }
        }
        for i in 0..e.children.len()
        {
            ctx.path.push(i);
            draw_element(&mut e.children[i], scale, ctx);
            ctx.path.pop();
        }
    }
    unsafe {
        // `tooltip` is dropped here: never leave raygui pointing to it.
        ffi::GuiSetTooltip(ptr::null());
        ffi::GuiSetState(prev_state);
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn loads_screen_without_window()
    {
        let path = std::env::temp_dir().join("sigma_ui_test_screen.yml");
        std::fs::write(
            &path,
            "Screen:\n  Size: [800, 600]\n  Scale: Fit\nElements:\n  - Type: Window\n    Title: Menu\n    Anchor: Center\n    Children:\n      - Type: Slider\n        Id: volume\n        Value: 40\n        Action: VolumeChanged\n      - Type: TextBox\n        Id: name\n        Text: abc\n        MaxLength: 4\n        Tint: \"#ff0000\"\n",
        )
        .unwrap();
        let mut s = Screen::default();
        s.load(path.to_str().unwrap()).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(s.scale_mode, 1);
        assert_eq!(s.root.children[0].anchor, 4);
        assert_eq!(s.value("volume"), 40.0);
        s.set_value("volume", 0.5);
        assert_eq!(s.value("volume"), 0.5);
        s.set_text("name", "toolong");
        let e = s.find("name").unwrap();
        assert_eq!(e.buffer_text(), "tool");
        assert_eq!((e.tint.r, e.tint.g, e.tint.a), (255, 0, 255));
        s.on("VolumeChanged", |_| {}).on("Quit", |_| {});
        assert_eq!(s.handlers.len(), 2);
        assert!(!s.triggered("Quit"));
    }

    #[test]
    fn fill_crops_image_from_the_given_side()
    {
        let r = |x, y, width, height| Rectangle { x, y, width, height };
        let src = r(0.0, 0.0, 20.0, 10.0);
        let dst = r(100.0, 50.0, 40.0, 20.0);
        let f = |from, p| {
            let (s, d) = fill_rects(src, dst, from, p);
            ([s.x, s.y, s.width, s.height], [d.x, d.y, d.width, d.height])
        };
        assert_eq!(f("Left", 0.25), ([0.0, 0.0, 5.0, 10.0], [100.0, 50.0, 10.0, 20.0]));
        assert_eq!(f("Right", 0.25), ([15.0, 0.0, 5.0, 10.0], [130.0, 50.0, 10.0, 20.0]));
        assert_eq!(f("Top", 0.5), ([0.0, 0.0, 20.0, 5.0], [100.0, 50.0, 40.0, 10.0]));
        assert_eq!(f("Bottom", 0.5), ([0.0, 5.0, 20.0, 5.0], [100.0, 60.0, 40.0, 10.0]));
        assert_eq!(f("Nope", 0.5).1, [100.0, 50.0, 40.0, 20.0]);
    }

    #[test]
    fn cover_fills_the_area_keeping_proportions()
    {
        let area = |w, h| Rectangle { x: 0.0, y: 0.0, width: w, height: h };
        let img  = Vector2 { x: 640.0, y: 360.0 };
        // 4:3 window: the 16:9 image is as tall as the area, wider than it (cropped on the sides).
        let s = cover_size(img, area(640.0, 480.0));
        assert!((s.x - 480.0 * 16.0 / 9.0).abs() < 1e-3 && s.y == 480.0);
        // Ultra-wide: as wide as the area.
        let s = cover_size(img, area(1280.0, 360.0));
        assert_eq!((s.x, s.y), (1280.0, 720.0));
    }

    #[test]
    fn nine_slice_keeps_corners_and_stretches_the_middle()
    {
        let r = |x, y, width, height| Rectangle { x, y, width, height };
        let parts = nine_slice(r(0.0, 0.0, 30.0, 30.0), r(100.0, 0.0, 200.0, 90.0), [10.0, 10.0, 10.0, 10.0], 2.0);
        assert_eq!(parts.len(), 9);
        let (s, d) = parts[0];
        assert_eq!([s.width, s.height, d.x, d.width, d.height], [10.0, 10.0, 100.0, 20.0, 20.0]);
        let (s, d) = parts[4];
        assert_eq!([s.x, s.width, d.x, d.y, d.width, d.height], [10.0, 10.0, 120.0, 20.0, 160.0, 50.0]);
        let (_, d) = parts[8];
        assert_eq!([d.x + d.width, d.y + d.height], [300.0, 90.0]);
        // Box smaller than the borders: they shrink, nothing overlaps.
        let parts = nine_slice(r(0.0, 0.0, 30.0, 30.0), r(0.0, 0.0, 10.0, 10.0), [10.0, 10.0, 10.0, 10.0], 1.0);
        assert!(parts.iter().all(|(_, d)| d.x + d.width <= 10.0 && d.y + d.height <= 10.0));
    }

    #[test]
    fn loads_tilemap()
    {
        let path = std::env::temp_dir().join("sigma_ui_test_tilemap.yml");
        std::fs::write(
            &path,
            "Elements:\n  - Type: Tilemap\n    TileSize: [8, 8]\n    Tiles:\n      - 0 1 .\n      - . 12\n",
        )
        .unwrap();
        let mut s = Screen::default();
        s.load(path.to_str().unwrap()).unwrap();
        std::fs::remove_file(&path).ok();
        let e = &s.root.children[0];
        assert_eq!(e.grid, (3, 2));
        assert_eq!(e.tile_size.x, 8.0);
        assert_eq!(e.tiles, vec![0, 1, -1, -1, 12, -1]);
    }

    #[test]
    fn children_sorted_by_z_stable()
    {
        let path = std::env::temp_dir().join("sigma_ui_test_z.yml");
        std::fs::write(
            &path,
            "Elements:\n  - {Type: Label, Id: top, Z: 600}\n  - {Type: Label, Id: a}\n  - {Type: Label, Id: under, Z: -1}\n  - {Type: Label, Id: b}\n",
        )
        .unwrap();
        let mut s = Screen::default();
        s.load(path.to_str().unwrap()).unwrap();
        std::fs::remove_file(&path).ok();
        let ids: Vec<_> = s.root.children.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["under", "a", "b", "top"]);
    }

    #[test]
    fn reads_components_and_prefab()
    {
        let path = std::env::temp_dir().join("sigma_ui_test_components.yml");
        std::fs::write(
            &path,
            "Elements:\n  - Type: Image\n    Id: tank\n    Slice: [1, 2, 3, 4]\n    Prefab: Tank\n    Components:\n      Health: {Max: 300}\n      Solid: {}\n    Children:\n      - {Type: Image, Components: {Health: {Max: 5}}}\n  - {Type: Label}\n",
        )
        .unwrap();
        let mut s = Screen::default();
        s.load(path.to_str().unwrap()).unwrap();
        std::fs::remove_file(&path).ok();
        let tanks = s.with_component("Health");
        assert_eq!(tanks.len(), 2);
        assert_eq!(tanks[0].prefab, "Tank");
        assert_eq!(
            tanks[0].component("Health").unwrap().get("Max").as_int(),
            300
        );
        assert!(tanks[0].has_component("Solid"));
        assert_eq!(tanks[0].slice, Some([1.0, 2.0, 3.0, 4.0]));
        assert_eq!(tanks[1].slice, None);
        assert!(!tanks[1].has_component("Solid"));
        assert_eq!(s.with_component("Missing").len(), 0);
    }

    #[test]
    fn style_font_is_relative_to_yml()
    {
        let dir = std::env::temp_dir().join("sigma_ui_test_font");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("menu.yml");
        std::fs::write(
            &path,
            "Styles:\n  Title: {TextSize: 20, Font: \"../fonts/pixel.ttf\"}\n",
        )
        .unwrap();
        let mut s = Screen::default();
        s.load(path.to_str().unwrap()).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        let font = G.with(|g| g.borrow().styles["Title"].font.clone());
        assert_eq!(
            font,
            format!("{}/../fonts/pixel.ttf", dir.to_str().unwrap())
        );
    }
}
