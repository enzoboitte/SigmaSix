use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Mutex;

use rapier2d::prelude::*;
use sigma_ecs::{Entity, Registry};

use crate::components::{Collider as ColliderComp, PreviousTransform2D, Rigidbody, Transform2D};
use crate::core::system::System;
use crate::ecs::systems::collision::CollisionSystem;

const DEG2RAD: f32 = std::f32::consts::PI / 180.0;

/// Collects rapier collision events during a step (replaces the Box2D contact listener).
#[derive(Default)]
struct EventCollector
{
    events: Mutex<Vec<CollisionEvent>>,
}

impl EventHandler for EventCollector
{
    fn handle_collision_event(
        &self,
        _bodies: &RigidBodySet,
        _colliders: &ColliderSet,
        event: CollisionEvent,
        _contact_pair: Option<&ContactPair>,
    )
    { self.events.lock().unwrap().push(event); }

    fn handle_contact_force_event(
        &self,
        _dt: Real,
        _bodies: &RigidBodySet,
        _colliders: &ColliderSet,
        _contact_pair: &ContactPair,
        _total_force_magnitude: Real,
    )
    {}
}

/// Rigid body simulation (rapier2d port of the Box2D `PhysicsSystem`).
pub struct PhysicsSystem
{
    collisions:             Rc<RefCell<CollisionSystem>>,
    gravity:                Vector<Real>,
    integration_parameters: IntegrationParameters,
    pipeline:               PhysicsPipeline,
    islands:                IslandManager,
    broad_phase:            DefaultBroadPhase,
    narrow_phase:           NarrowPhase,
    bodies:                 RigidBodySet,
    colliders:              ColliderSet,
    impulse_joints:         ImpulseJointSet,
    multibody_joints:       MultibodyJointSet,
    ccd_solver:             CCDSolver,
    events:                 EventCollector,
    entity_bodies:          HashMap<Entity, RigidBodyHandle>,
    /// Collider -> entity, kept until the step after removal so end-of-contact
    /// events of destroyed bodies can still be reported (like Box2D's EndContact).
    collider_entities:      HashMap<ColliderHandle, Entity>,
}

impl PhysicsSystem
{
    pub const PIXELS_PER_METER: f32 = 100.0;

    pub fn new(collisions: Rc<RefCell<CollisionSystem>>) -> Self
    {
        Self
        {
            collisions,
            gravity: vector![0.0, 9.8],
            integration_parameters: IntegrationParameters::default(),
            pipeline: PhysicsPipeline::new(),
            islands: IslandManager::new(),
            broad_phase: DefaultBroadPhase::new(),
            narrow_phase: NarrowPhase::new(),
            bodies: RigidBodySet::new(),
            colliders: ColliderSet::new(),
            impulse_joints: ImpulseJointSet::new(),
            multibody_joints: MultibodyJointSet::new(),
            ccd_solver: CCDSolver::new(),
            events: EventCollector::default(),
            entity_bodies: HashMap::new(),
            collider_entities: HashMap::new(),
        }
    }

    fn remove_stale_bodies(&mut self, reg: &mut Registry)
    {
        let stale: Vec<Entity> = self
            .entity_bodies
            .keys()
            .copied()
            .filter(|&e| {
                !reg.has::<ColliderComp>(e)
                    || !reg.has::<Transform2D>(e)
                    // Sensor switched (ghost): the body is rebuilt with the new setting.
                    || self.bodies[self.entity_bodies[&e]]
                        .colliders()
                        .first()
                        .is_some_and(|&c| {
                            reg.try_get_untracked::<ColliderComp>(e)
                                .is_some_and(|comp| self.colliders[c].is_sensor() != comp.is_trigger)
                        })
            })
            .collect();
        for e in stale
        {
            if let Some(handle) = self.entity_bodies.remove(&e)
            {
                self.bodies.remove(
                    handle,
                    &mut self.islands,
                    &mut self.colliders,
                    &mut self.impulse_joints,
                    &mut self.multibody_joints,
                    true,
                );
            }
        }
    }

    fn create_missing_bodies(&mut self, reg: &mut Registry)
    {
        let ppm = Self::PIXELS_PER_METER;
        for e in reg.entities_with::<ColliderComp>()
        {
            if !reg.has::<Transform2D>(e) || self.entity_bodies.contains_key(&e)
            { continue; }
            let collider      = *reg.get::<ColliderComp>(e);
            let transform     = *reg.get::<Transform2D>(e);
            let has_rigidbody = reg.has::<Rigidbody>(e);
            let rb            = if has_rigidbody
            { *reg.get::<Rigidbody>(e) }
            else
            { Rigidbody::default() };

            // Kinematic rigidbodies are static in the original game.
            let dynamic = has_rigidbody && !rb.is_kinematic;
            let builder = if dynamic
            { RigidBodyBuilder::dynamic() }
            else
            { RigidBodyBuilder::fixed() };
            let body = builder
                .translation(vector![transform.x / ppm, transform.y / ppm])
                .rotation(transform.angle * DEG2RAD)
                .gravity_scale(rb.gravity_scale)
                .user_data(e as u128)
                .build();
            let body_handle = self.bodies.insert(body);

            let half_w    = collider.w / (2.0 * ppm);
            let half_h    = collider.h / (2.0 * ppm);
            let mut shape = ColliderBuilder::cuboid(half_w, half_h)
                .translation(vector![collider.offset_x / ppm, collider.offset_y / ppm])
                .sensor(collider.is_trigger)
                .active_events(ActiveEvents::COLLISION_EVENTS)
                .user_data(e as u128);
            if dynamic && half_w > 0.0 && half_h > 0.0
            { shape = shape.density(rb.mass / (4.0 * half_w * half_h)); }
            let collider_handle =
                self.colliders
                    .insert_with_parent(shape.build(), body_handle, &mut self.bodies);

            self.entity_bodies.insert(e, body_handle);
            self.collider_entities.insert(collider_handle, e);
            reg.add(
                e,
                PreviousTransform2D
                {
                    x: transform.x,
                    y: transform.y,
                },
            );
        }
    }

    fn sync_bodies_from_components(&mut self, reg: &mut Registry)
    {
        let ppm = Self::PIXELS_PER_METER;
        for (&e, &handle) in &self.entity_bodies
        {
            let Some(body) = self.bodies.get_mut(handle)
            else
            { continue; };

            if reg.has::<Transform2D>(e)
            {
                let t = *reg.get::<Transform2D>(e);
                reg.add(e, PreviousTransform2D { x: t.x, y: t.y });

                if let Some(stats) = reg.try_get_untracked::<sigma_blueprint::Stats>(e)
                {
                    let pos = vector![t.x / ppm, t.y / ppm];
                    if (body.translation() - pos).norm_squared() > 1e-10
                    { body.set_translation(pos, true); }
                    body.lock_translations(stats.movement_locked, true);
                }
                let angle   = t.angle * DEG2RAD;
                let current = body.rotation().angle();
                let diff    = (current - angle).sin().atan2((current - angle).cos());
                if diff.abs() > 1e-5
                { body.set_rotation(Rotation::new(angle), true); }
            }

            if !reg.has::<Rigidbody>(e) || !body.is_dynamic()
            { continue; }
            let rb = *reg.get::<Rigidbody>(e);
            body.set_linvel(vector![rb.vx / ppm, rb.vy / ppm], true);
            body.set_gravity_scale(rb.gravity_scale, true);
            body.set_linear_damping(rb.drag);
        }
    }

    fn write_back(&mut self, reg: &mut Registry)
    {
        let ppm = Self::PIXELS_PER_METER;
        for (&e, &handle) in &self.entity_bodies
        {
            let Some(body) = self.bodies.get(handle)
            else
            { continue; };
            if !reg.has::<Transform2D>(e)
            { continue; }
            let position  = body.translation();
            let transform = reg.get::<Transform2D>(e);
            transform.x   = position.x * ppm;
            transform.y   = position.y * ppm;

            if body.is_dynamic() && reg.has::<Rigidbody>(e)
            {
                let velocity = body.linvel();
                let rb       = reg.get::<Rigidbody>(e);
                rb.vx        = velocity.x * ppm;
                rb.vy        = velocity.y * ppm;
            }
        }
    }

    fn dispatch_collision_events(&mut self)
    {
        let events         = std::mem::take(&mut *self.events.events.lock().unwrap());
        let mut collisions = self.collisions.borrow_mut();
        for event in &events
        {
            let (h1, h2) = (event.collider1(), event.collider2());
            if self.colliders.contains(h1) && self.colliders.contains(h2)
            { collisions.feed(event, &self.colliders, &self.bodies); }
            else if let (Some(&a), Some(&b)) = (
                self.collider_entities.get(&h1),
                self.collider_entities.get(&h2),
            )
            { collisions.record(a, b, event.started()); }
        }
        let colliders = &self.colliders;
        self.collider_entities.retain(|h, _| colliders.contains(*h));
    }
}

impl System for PhysicsSystem
{
    fn fixed_update(&mut self, reg: &mut Registry, dt: f32)
    {
        self.remove_stale_bodies(reg);
        self.create_missing_bodies(reg);
        self.sync_bodies_from_components(reg);

        self.integration_parameters.dt = dt;
        self.pipeline.step(
            &self.gravity,
            &self.integration_parameters,
            &mut self.islands,
            &mut self.broad_phase,
            &mut self.narrow_phase,
            &mut self.bodies,
            &mut self.colliders,
            &mut self.impulse_joints,
            &mut self.multibody_joints,
            &mut self.ccd_solver,
            None,
            &(),
            &self.events,
        );

        self.dispatch_collision_events();
        self.write_back(reg);
    }
}
