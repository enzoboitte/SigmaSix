use raylib::ffi::{self, Rectangle, Texture2D, Vector2};
use sigma_ecs::{Entity, Registry};

use crate::components::{
    Dead, LocalPlayer, MatchPlayer, ShaderComponent, ShaderUniform, Sprite, Transform2D, WHITE,
};
use crate::core::system::System;
use crate::ecs::systems::interpolation::render_position;
use crate::render::layers;
use crate::render::shader_manager::ShaderManager;

/// Draws `Sprite`s sorted by layer (`Transform2D::z`, corpses on `layers::CORPSE`), stable via
/// entity id.
#[derive(Default)]
pub struct RenderSystem
{
    shaders: ShaderManager,
    white:   Option<Texture2D>,
}

impl System for RenderSystem
{
    fn draw(&mut self, r: &mut Registry)
    {
        let mut order: Vec<(Entity, i32)> = Vec::new();
        for e in r.entities_with::<Sprite>()
        {
            let Some(z) = r.try_get_untracked::<Transform2D>(e).map(|t| t.z)
            else
            { continue; };
            order.push((e, if r.has::<Dead>(e) { layers::CORPSE } else { z }));
        }
        order.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));

        for (e, _) in order
        {
            let mut s = *r.get_untracked::<Sprite>(e);
            // Spectators: invisible to the others, see-through for themselves.
            if r.try_get_untracked::<MatchPlayer>(e).is_some_and(|m| m.ghost)
            {
                if !r.has::<LocalPlayer>(e)
                { continue; }
                s.color.a = 90;
            }
            // Corpse: darkened so it no longer reads as a live enemy.
            if r.has::<Dead>(e)
            { s.color = unsafe { ffi::ColorBrightness(s.color, -0.55) }; }
            let mut t = *r.get_untracked::<Transform2D>(e);
            let pos   = render_position(r, e);
            t.x       = pos.x;
            t.y       = pos.y;
            if let Some(sc) = r.try_get_untracked::<ShaderComponent>(e)
            { self.draw_with_shader(&sc, &t, &s); }
            else
            {
                unsafe {
                    ffi::DrawRectanglePro(
                        Rectangle
                        {
                            x:      t.x,
                            y:      t.y,
                            width:  s.w,
                            height: s.h,
                        },
                        Vector2
                        {
                            x: s.w / 2.0,
                            y: s.h / 2.0,
                        },
                        t.angle,
                        s.color,
                    );
                }
            }
        }
    }
}

impl RenderSystem
{
    /// Quad enlarged by `thickness` px; the outline shader colors the border.
    fn draw_with_shader(&mut self, sc: &ShaderComponent, t: &Transform2D, s: &Sprite)
    {
        let white = *self.white.get_or_insert_with(|| unsafe {
            let img = ffi::GenImageColor(1, 1, WHITE);
            let tex = ffi::LoadTextureFromImage(img);
            ffi::UnloadImage(img);
            tex
        });

        let fs         = format!("assets/shaders/{}.fs", sc.name);
        let sh         = *self.shaders.load(&sc.name, None, Some(&fs));
        let is_outline = sc.name == "outline";
        let thickness  = match sc.uniforms.get("thickness")
        {
            Some(ShaderUniform::Float(v)) => *v,
            _ => 3.0,
        };

        let extra  = if is_outline { 2.0 * thickness } else { 0.0 };
        let width  = s.w + extra;
        let height = s.h + extra;
        if is_outline
        {
            ShaderManager::set_vec2(&sh, ShaderManager::location(&sh, "size"), [width, height]);
            ShaderManager::set_float(&sh, ShaderManager::location(&sh, "thickness"), thickness);
            ShaderManager::set_vec4(&sh, ShaderManager::location(&sh, "outlineColor"), [1.0; 4]);
        }

        for (name, value) in &sc.uniforms
        {
            let loc = ShaderManager::location(&sh, name);
            if loc < 0
            { continue; }
            match value
            {
                ShaderUniform::Float(v) => ShaderManager::set_float(&sh, loc, *v),
                ShaderUniform::Vec2(v) => ShaderManager::set_vec2(&sh, loc, [v.x, v.y]),
                ShaderUniform::Vec4(v) => ShaderManager::set_vec4(&sh, loc, [v.x, v.y, v.z, v.w]),
            }
        }

        unsafe {
            ffi::BeginShaderMode(sh);
            ffi::DrawTexturePro(
                white,
                Rectangle
                {
                    x:      0.0,
                    y:      0.0,
                    width:  1.0,
                    height: 1.0,
                },
                Rectangle
                {
                    x: t.x,
                    y: t.y,
                    width,
                    height,
                },
                Vector2
                {
                    x: width / 2.0,
                    y: height / 2.0,
                },
                t.angle,
                s.color,
            );
            ffi::EndShaderMode();
        }
    }
}
