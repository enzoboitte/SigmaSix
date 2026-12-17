//! Round minimap, top right: the map seen from above around the local player, and a dot for
//! every entity with a [`MinimapMarker`]. Its place and size come from `assets/ui/minimap.yml`.

use std::cell::RefCell;
use std::rc::Rc;

use raylib::ffi::{self, Color, Rectangle, RenderTexture2D, Shader, Vector2};
use sigma_ecs::Registry;
use sigma_ui::Screen;

use crate::components::{MatchPlayer, MinimapMarker, Transform2D};
use crate::core::system::System;
use crate::ecs::systems::interpolation::render_position;
use crate::net::local_player;
use crate::render::shader_manager::ShaderManager;

/// World units from the player to the minimap border.
const VIEW_RADIUS: f32 = 700.0;
/// Map texture resolution: texels per world unit.
const TEXTURE_SCALE: f32 = 0.125;

const BACKGROUND: Color = Color { r: 18, g: 17, b: 16, a: 255 };
const BORDER: Color = Color { r: 89, g: 76, b: 41, a: 255 };
const GOLD: Color = Color { r: 196, g: 153, b: 67, a: 255 };

/// Minimap position of a point `rel` world units away from the player, `None` if it is out of
/// view. `radius` is the minimap radius in pixels; `edge` sticks far points to the border.
fn to_minimap(rel: Vector2, radius: f32, size: f32, edge: bool) -> Option<Vector2>
{
    let k    = radius / VIEW_RADIUS;
    let p    = Vector2 { x: rel.x * k, y: rel.y * k };
    let len  = (p.x * p.x + p.y * p.y).sqrt();
    let room = (radius - size).max(0.0);
    if len <= room
    { Some(p) }
    else if edge
    { Some(Vector2 { x: p.x / len * room, y: p.y / len * room }) }
    else
    { None }
}

/// Arrow pointing along `angle` (degrees): tip, left wing, notch, right wing.
/// Long and narrow so the aim reads at a glance.
fn arrow(c: Vector2, angle: f32, size: f32) -> [Vector2; 4]
{
    let at = |deg: f32, len: f32| {
        let a = (angle + deg).to_radians();
        Vector2 { x: c.x + a.cos() * len, y: c.y + a.sin() * len }
    };
    [at(0.0, size * 1.1), at(130.0, size), at(180.0, size * 0.45), at(-130.0, size)]
}

/// Raylib only fills counter-clockwise triangles: order the points whatever their winding.
unsafe fn fill_triangle(a: Vector2, b: Vector2, c: Vector2, color: Color)
{
    let cross = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    if cross < 0.0
    { ffi::DrawTriangle(a, b, c, color); }
    else
    { ffi::DrawTriangle(a, c, b, color); }
}

pub struct MinimapSystem
{
    screen: Screen,
    map:    Rc<RefCell<Screen>>,
    origin: Vector2,
    shader: Shader,
    target: Option<RenderTexture2D>,
}

impl MinimapSystem
{
    /// `map` is drawn at `origin` in the world (same as the game draws it).
    pub fn new(map: Rc<RefCell<Screen>>, origin: Vector2) -> Self
    {
        let shader =
            unsafe { ffi::LoadShader(std::ptr::null(), c"assets/shaders/minimap.fs".as_ptr()) };
        Self
        {
            screen: Screen::new("assets/ui/minimap.yml"),
            map,
            origin,
            shader,
            target: None,
        }
    }

    /// The whole map, small, rendered once (outside the frame: `draw_frame` borrows the map).
    fn bake(&mut self)
    {
        let size = self.map.borrow().size();
        let (w, h) = ((size.x * TEXTURE_SCALE) as i32, (size.y * TEXTURE_SCALE) as i32);
        if w <= 0 || h <= 0
        { return; }
        unsafe {
            let t = ffi::LoadRenderTexture(w, h);
            ffi::SetTextureFilter(t.texture, ffi::TextureFilter::TEXTURE_FILTER_BILINEAR as i32);
            ffi::BeginTextureMode(t);
            ffi::ClearBackground(BACKGROUND);
            self.map.borrow_mut().draw_world(Vector2 { x: 0.0, y: 0.0 }, TEXTURE_SCALE);
            ffi::EndTextureMode();
            self.target = Some(t);
        }
    }
}

impl Drop for MinimapSystem
{
    fn drop(&mut self)
    {
        unsafe {
            if let Some(t) = self.target.take()
            { ffi::UnloadRenderTexture(t); }
            if self.shader.id != 0
            { ffi::UnloadShader(self.shader); }
        }
    }
}

impl System for MinimapSystem
{
    fn update(&mut self, _r: &mut Registry, _dt: f32)
    {
        if self.target.is_none()
        { self.bake(); }
    }

    fn draw_ui(&mut self, r: &mut Registry)
    {
        // Lays the screen out (bounds of "view"); it draws nothing itself.
        self.screen.draw();
        let Some(b) = self.screen.find("view").map(|e| e.bounds)
        else
        { return; };
        let Some(me) = local_player(r)
        else
        { return; };
        let radius = b.width.min(b.height) / 2.0;
        let center = Vector2 { x: b.x + b.width / 2.0, y: b.y + b.height / 2.0 };
        let pos    = render_position(r, me);
        let ui     = radius / 50.0; // marker sizes are given for the 100 px reference minimap

        unsafe {
            ffi::DrawCircleV(center, radius, BACKGROUND);

            // Map: the square around the player, cut into a disc by the shader.
            if let Some(t) = self.target
            {
                let (tw, th) = (t.texture.width as f32, t.texture.height as f32);
                let view     = VIEW_RADIUS * TEXTURE_SCALE;
                let cx       = (pos.x - self.origin.x) * TEXTURE_SCALE;
                let cy       = (pos.y - self.origin.y) * TEXTURE_SCALE;
                // A render texture is upside down: read it from the bottom.
                let src = Rectangle { x: cx - view, y: th - (cy + view), width: 2.0 * view, height: -2.0 * view };
                let uv  = [src.x / tw, (th - cy - view) / th, src.width / tw, 2.0 * view / th];
                let dst = Rectangle { x: center.x - radius, y: center.y - radius, width: 2.0 * radius, height: 2.0 * radius };
                ShaderManager::set_vec4(&self.shader, ShaderManager::location(&self.shader, "uSrc"), uv);
                ffi::BeginShaderMode(self.shader);
                ffi::DrawTexturePro(t.texture, src, dst, Vector2 { x: 0.0, y: 0.0 }, 0.0, Color { r: 255, g: 255, b: 255, a: 255 });
                ffi::EndShaderMode();
            }

            let markers: Vec<_> = r
                .entities_with::<MinimapMarker>()
                .into_iter()
                .filter(|&e| e != me)
                .filter(|&e| !r.try_get_untracked::<MatchPlayer>(e).is_some_and(|m| m.ghost))
                .filter_map(|e| r.try_get_untracked::<MinimapMarker>(e).map(|m| (e, *m)))
                .collect();
            for (e, m) in markers
            {
                if !r.has::<Transform2D>(e)
                { continue; }
                let p   = render_position(r, e);
                let rel = Vector2 { x: p.x - pos.x, y: p.y - pos.y };
                if let Some(d) = to_minimap(rel, radius, m.size * ui, m.edge)
                {
                    let c = ffi::GetColor(m.color);
                    ffi::DrawCircleV(Vector2 { x: center.x + d.x, y: center.y + d.y }, m.size * ui, c);
                }
            }

            // Local player: an arrow pointing where they aim.
            let angle = r.try_get_untracked::<Transform2D>(me).map_or(0.0, |t| t.angle);
            let [tip, left, notch, right] = arrow(center, angle, 3.0 * ui);
            fill_triangle(tip, left, notch, GOLD);
            fill_triangle(tip, notch, right, GOLD);

            ffi::DrawRing(center, radius, radius + 2.0 * ui, 0.0, 360.0, 64, BORDER);
            ffi::DrawRing(center, radius + 2.0 * ui, radius + 3.0 * ui, 0.0, 360.0, 64, GOLD);
        }
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn arrow_tip_points_where_the_player_aims()
    {
        let c = Vector2 { x: 0.0, y: 0.0 };
        let [tip, left, _, right] = arrow(c, 90.0, 10.0); // aiming down (screen y)
        assert!(tip.x.abs() < 1e-4 && (tip.y - 11.0).abs() < 1e-4);
        // Wings behind the centre, on both sides.
        assert!(left.y < 0.0 && right.y < 0.0 && left.x * right.x < 0.0);
    }

    #[test]
    fn places_markers_in_the_disc()
    {
        let v = |x, y| Vector2 { x, y };
        // Half the view radius to the right: half the minimap radius.
        let p = to_minimap(v(VIEW_RADIUS / 2.0, 0.0), 50.0, 2.0, false).unwrap();
        assert!((p.x - 25.0).abs() < 1e-4 && p.y == 0.0);
        // Out of view: hidden, or on the border (inside by its size) for objectives.
        assert!(to_minimap(v(0.0, VIEW_RADIUS * 3.0), 50.0, 2.0, false).is_none());
        let p = to_minimap(v(0.0, VIEW_RADIUS * 3.0), 50.0, 2.0, true).unwrap();
        assert!((p.y - 48.0).abs() < 1e-4 && p.x == 0.0);
    }
}
