use std::cell::RefCell;
use std::rc::Rc;

use sigma_ecs::Registry;
use sigma_ui::{Element, Screen};

use crate::components::{RenderTransform2D, Transform2D, Tree};
use crate::core::system::System;
use crate::net::local_player;

/// Opacity used when the `Tree` component has no `opacity` field.
const DEFAULT_OPACITY: f32 = 0.5;

struct TreeState
{
    /// Child indices from the map root to the element.
    path:       Vec<usize>,
    tree:       Tree,
    /// Alpha of the element as loaded from the map (`Tint`).
    base_alpha: f32,
    alpha:      f32,
}

pub struct PlayerUnderTree
{
    map:            Rc<RefCell<Screen>>,
    trees:          Vec<TreeState>,
    /// Alpha change per second (fade in/out).
    pub fade_speed: f32,
}

impl PlayerUnderTree
{
    pub fn new(map: Rc<RefCell<Screen>>) -> Self
    {
        fn walk(e: &Element, path: &mut Vec<usize>, out: &mut Vec<TreeState>)
        {
            if let Some(c) = e.component("Tree")
            {
                let base_alpha = e.tint.a as f32;
                out.push(TreeState
                {
                    path: path.clone(),
                    tree: Tree
                    {
                        opacity: c
                            .get("opacity")
                            .as_float_or(DEFAULT_OPACITY)
                            .clamp(0.0, 1.0),
                    },
                    base_alpha,
                    alpha: base_alpha,
                });
            }
            for (i, child) in e.children.iter().enumerate()
            {
                path.push(i);
                walk(child, path, out);
                path.pop();
            }
        }
        let mut trees = Vec::new();
        walk(&map.borrow().root, &mut Vec::new(), &mut trees);
        Self
        {
            map,
            trees,
            fade_speed: 4.0 * 255.0,
        }
    }
}

fn element_mut<'a>(root: &'a mut Element, path: &[usize]) -> Option<&'a mut Element>
{ path.iter().try_fold(root, |e, &i| e.children.get_mut(i)) }

impl System for PlayerUnderTree
{
    fn update(&mut self, r: &mut Registry, dt: f32)
    {
        let pos = local_player(r).and_then(|p| {
            r.try_get_untracked::<RenderTransform2D>(p)
                .map(|t| (t.x, t.y))
                .or_else(|| r.try_get_untracked::<Transform2D>(p).map(|t| (t.x, t.y)))
        });

        let mut map = self.map.borrow_mut();
        let step    = self.fade_speed * dt;
        for t in &mut self.trees
        {
            let Some(e) = element_mut(&mut map.root, &t.path)
            else
            { continue; };
            // `bounds` is in world coordinates (the map is drawn inside the camera).
            let b      = e.bounds;
            let under  = pos.is_some_and(|(x, y)| { x >= b.x && x <= b.x + b.width && y >= b.y && y <= b.y + b.height });
            let target = if under
            { t.base_alpha * t.tree.opacity }
            else
            { t.base_alpha };
            t.alpha = if t.alpha < target
            { (t.alpha + step).min(target) }
            else
            { (t.alpha - step).max(target) };
            e.tint.a = t.alpha.round() as u8;
        }
    }
}
