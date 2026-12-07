use sigma_ecs::Registry;

/// Base interface for systems (input, physics, rendering...).
pub trait System
{
    fn fixed_update(&mut self, _reg: &mut Registry, _dt: f32) {}
    fn update(&mut self, _reg: &mut Registry, _dt: f32) {}
    /// World pass (inside the camera).
    fn draw(&mut self, _reg: &mut Registry) {}
    /// World pass, above entities and map canopies (`layers::OVERLAY`).
    fn draw_overlay(&mut self, _reg: &mut Registry) {}
    fn draw_ui(&mut self, _reg: &mut Registry) {}
}
