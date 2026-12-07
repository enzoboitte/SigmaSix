use rapier2d::prelude::{ColliderHandle, ColliderSet, RigidBodySet};
use sigma_ecs::{Entity, Registry};

use crate::core::system::System;

/// Contact between two entities, recorded when it begins or ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CollisionEvent
{
    pub a:     Entity,
    pub b:     Entity,
    pub began: bool,
}

/// Collects contact begin/end events produced by the physics step and exposes
/// them for one fixed step. Replaces the Box2D `b2ContactListener`: the physics
/// system forwards rapier collision events through [`CollisionSystem::feed`].
#[derive(Default)]
pub struct CollisionSystem
{
    pending_events: Vec<CollisionEvent>,
    events:         Vec<CollisionEvent>,
}

impl CollisionSystem
{
    pub fn new() -> Self
    {
        Self::default()
    }

    /// Events published during the last fixed step.
    pub fn events(&self) -> &[CollisionEvent]
    {
        &self.events
    }

    /// Records a contact between two entities.
    pub fn record(&mut self, a: Entity, b: Entity, began: bool)
    {
        self.pending_events.push(CollisionEvent { a, b, began });
    }

    /// Feeds a rapier collision event. Entities are read from the `user_data`
    /// of the colliders' parent rigid bodies (falling back to the collider's own
    /// `user_data`), like Box2D's body user data pointer.
    pub fn feed(
        &mut self,
        event: &rapier2d::geometry::CollisionEvent,
        colliders: &ColliderSet,
        bodies: &RigidBodySet,
    )
    {
        let (h1, h2) = (event.collider1(), event.collider2());
        let (Some(a), Some(b)) = (
            Self::entity_of(h1, colliders, bodies),
            Self::entity_of(h2, colliders, bodies),
        )
        else
        {
            return;
        };
        self.record(a, b, event.started());
    }

    fn entity_of(
        h: ColliderHandle,
        colliders: &ColliderSet,
        bodies: &RigidBodySet,
    ) -> Option<Entity>
    {
        let collider = colliders.get(h)?;
        let data = collider
            .parent()
            .and_then(|bh| bodies.get(bh))
            .map(|body| body.user_data)
            .unwrap_or(collider.user_data);
        Some(data as Entity)
    }
}

impl System for CollisionSystem
{
    fn fixed_update(&mut self, _reg: &mut Registry, _dt: f32)
    {
        std::mem::swap(&mut self.events, &mut self.pending_events);
        self.pending_events.clear();
    }
}
