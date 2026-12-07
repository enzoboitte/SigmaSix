//! Minimal ECS: creates entities and stores components per type.

use std::any::{Any, TypeId};
use std::cell::{Cell, Ref, RefCell, RefMut};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

pub type Entity = u32;
pub const NULL_ENTITY: Entity = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChangeKind
{
    EntityCreated,
    EntityDestroyed,
    ComponentChanged,
}

/// A registry change. For entity events `component_type` is `TypeId::of::<()>()`
/// and `component` is `None`.
#[derive(Clone, Copy)]
pub struct Change<'a>
{
    pub kind:           ChangeKind,
    pub entity:         Entity,
    pub component_type: TypeId,
    pub component:      Option<&'a dyn Any>,
}

impl<'a> Change<'a>
{
    fn entity_event(kind: ChangeKind, entity: Entity) -> Self
    {
        Self
        {
            kind,
            entity,
            component_type: TypeId::of::<()>(),
            component: None,
        }
    }

    pub fn component_as<T: 'static>(&self) -> Option<&'a T>
    { self.component.and_then(|c| c.downcast_ref::<T>()) }
}

pub type ChangeListener = Box<dyn FnMut(&Change<'_>)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct InputQuery
{
    pub device: u8,
    pub action: u8,
    pub code:   i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct InputValue
{
    pub button: bool,
    pub x:      f32,
    pub y:      f32,
}

pub type InputProvider = Box<dyn Fn(Entity, &InputQuery, &InputValue) -> Option<InputValue>>;

/// RAII guard: while alive, no change notifications are recorded or emitted.
pub struct ChangeSuppression
{
    depth: Rc<Cell<usize>>,
}

impl Drop for ChangeSuppression
{
    fn drop(&mut self)
    { self.depth.set(self.depth.get() - 1); }
}

trait Pool
{
    fn remove(&mut self, e: Entity);
    fn component_mut(&mut self, e: Entity) -> Option<&dyn Any>;
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

impl<T: 'static> Pool for HashMap<Entity, RefCell<T>>
{
    fn remove(&mut self, e: Entity)
    { HashMap::remove(self, &e); }
    fn component_mut(&mut self, e: Entity) -> Option<&dyn Any>
    { self.get_mut(&e).map(|c| c.get_mut() as &dyn Any) }
    fn as_any(&self) -> &dyn Any
    { self }
    fn as_any_mut(&mut self) -> &mut dyn Any
    { self }
}

#[derive(Default)]
struct PendingChanges
{
    order: Vec<(Entity, TypeId)>,
    set:   HashSet<(Entity, TypeId)>,
}

impl PendingChanges
{
    fn insert(&mut self, change: (Entity, TypeId))
    {
        if self.set.insert(change)
        { self.order.push(change); }
    }
    fn take(&mut self) -> Vec<(Entity, TypeId)>
    {
        self.set.clear();
        std::mem::take(&mut self.order)
    }
}

pub struct Registry
{
    next:              Entity,
    pools:             HashMap<TypeId, Box<dyn Pool>>,
    change_listener:   Option<ChangeListener>,
    input_provider:    Option<InputProvider>,
    pending:           RefCell<PendingChanges>,
    suppression_depth: Rc<Cell<usize>>,
}

impl Default for Registry
{
    fn default() -> Self
    { Self::new() }
}

impl Registry
{
    pub fn new() -> Self
    {
        Self
        {
            next:              1,
            pools:             HashMap::new(),
            change_listener:   None,
            input_provider:    None,
            pending:           RefCell::default(),
            suppression_depth: Rc::new(Cell::new(0)),
        }
    }

    pub fn create(&mut self) -> Entity
    {
        self.flush_changes();
        let entity = self.next;
        self.next += 1;
        self.notify(&Change::entity_event(ChangeKind::EntityCreated, entity));
        entity
    }

    /// Creates an entity with an externally chosen id (e.g. mirroring a server id).
    /// Does not advance the local id counter: keep local ids in a separate range
    /// with [`Registry::set_next_entity`].
    pub fn create_with_id(&mut self, e: Entity) -> Entity
    {
        self.flush_changes();
        self.notify(&Change::entity_event(ChangeKind::EntityCreated, e));
        e
    }

    /// Next id returned by [`Registry::create`].
    pub fn set_next_entity(&mut self, next: Entity)
    { self.next = next; }

    /// Removes component `T` from `e`, returning it if present.
    pub fn remove<T: 'static>(&mut self, e: Entity) -> Option<T>
    {
        self.flush_changes();
        self.pool_mut::<T>().remove(&e).map(RefCell::into_inner)
    }

    pub fn destroy(&mut self, e: Entity)
    {
        self.flush_changes();
        self.notify(&Change::entity_event(ChangeKind::EntityDestroyed, e));
        for pool in self.pools.values_mut()
        { pool.remove(e); }
    }

    pub fn add<T: 'static>(&mut self, e: Entity, component: T) -> &mut T
    {
        self.flush_changes();
        self.pool_mut::<T>().insert(e, RefCell::new(component));
        self.mark_changed(e, TypeId::of::<T>());
        self.flush_changes();
        self.pool_mut::<T>()
            .get_mut(&e)
            .expect("component just inserted")
            .get_mut()
    }

    pub fn has<T: 'static>(&mut self, e: Entity) -> bool
    {
        self.flush_changes();
        self.pool::<T>().is_some_and(|p| p.contains_key(&e))
    }

    /// Mutable access; marks the component as changed. Panics if missing.
    pub fn get<T: 'static>(&mut self, e: Entity) -> &mut T
    {
        self.try_get::<T>(e)
            .expect("Registry::get: entity has no such component")
    }

    /// Like `get` but returns `None` if the component is missing.
    pub fn try_get<T: 'static>(&mut self, e: Entity) -> Option<&mut T>
    {
        self.flush_changes();
        if !self.pool::<T>().is_some_and(|p| p.contains_key(&e))
        { return None; }
        self.mark_changed(e, TypeId::of::<T>());
        self.pool_mut::<T>().get_mut(&e).map(RefCell::get_mut)
    }

    /// Shared-borrow mutable access (several components can be held at once);
    /// marks changed. Panics if missing or if the same component is already borrowed.
    pub fn get_mut<T: 'static>(&self, e: Entity) -> RefMut<'_, T>
    {
        self.try_get_mut::<T>(e)
            .expect("Registry::get_mut: entity has no such component")
    }

    /// Like `get_mut` but returns `None` if the component is missing.
    pub fn try_get_mut<T: 'static>(&self, e: Entity) -> Option<RefMut<'_, T>>
    {
        let cell      = self.pool::<T>()?.get(&e)?;
        let component = cell
            .try_borrow_mut()
            .expect("Registry::get_mut: component already borrowed");
        self.mark_changed(e, TypeId::of::<T>());
        Some(component)
    }

    /// Read access without change tracking. Panics if missing or mutably borrowed.
    pub fn get_untracked<T: 'static>(&self, e: Entity) -> Ref<'_, T>
    {
        self.try_get_untracked::<T>(e)
            .expect("Registry::get_untracked: entity has no such component")
    }

    pub fn try_get_untracked<T: 'static>(&self, e: Entity) -> Option<Ref<'_, T>>
    {
        self.pool::<T>().and_then(|p| p.get(&e)).map(|c| {
            c.try_borrow()
                .expect("Registry::get_untracked: component already mutably borrowed")
        })
    }

    /// Mutable access without change tracking. Panics if missing.
    pub fn get_untracked_mut<T: 'static>(&mut self, e: Entity) -> &mut T
    {
        self.pool_mut::<T>()
            .get_mut(&e)
            .expect("Registry::get_untracked_mut: entity has no such component")
            .get_mut()
    }

    /// Calls `f(entity, &mut component)` for each entity owning `T`, marking each as changed.
    pub fn each<T: 'static, F: FnMut(Entity, &mut T)>(&mut self, mut f: F)
    {
        self.flush_changes();
        let tracking = self.tracking();
        let type_id  = TypeId::of::<T>();
        let pool     = self
            .pools
            .entry(type_id)
            .or_insert_with(|| Box::new(HashMap::<Entity, RefCell<T>>::new()))
            .as_any_mut()
            .downcast_mut::<HashMap<Entity, RefCell<T>>>()
            .expect("pool type mismatch");
        let pending = self.pending.get_mut();
        for (&e, c) in pool.iter_mut()
        {
            f(e, c.get_mut());
            if tracking
            { pending.insert((e, type_id)); }
        }
        self.flush_changes();
    }

    /// Entity ids owning `T` (for systems needing several components at once).
    pub fn entities_with<T: 'static>(&self) -> Vec<Entity>
    {
        self.pool::<T>()
            .map(|p| p.keys().copied().collect())
            .unwrap_or_default()
    }

    pub fn set_change_listener<F: FnMut(&Change<'_>) + 'static>(&mut self, listener: F)
    {
        self.flush_changes();
        self.change_listener = Some(Box::new(listener));
    }

    pub fn clear_change_listener(&mut self)
    {
        self.flush_changes();
        self.change_listener = None;
    }

    pub fn flush_changes(&mut self)
    {
        if self.suppression_depth.get() != 0
        { return; }
        let Some(listener) = self.change_listener.as_mut()
        else
        { return; };
        for (entity, type_id) in self.pending.get_mut().take()
        {
            let Some(pool) = self.pools.get_mut(&type_id)
            else
            { continue; };
            if let Some(component) = pool.component_mut(entity)
            {
                listener(&Change
                {
                    kind: ChangeKind::ComponentChanged,
                    entity,
                    component_type: type_id,
                    component: Some(component),
                });
            }
        }
    }

    /// Suppresses change tracking until the returned guard is dropped.
    pub fn suppress_changes(&self) -> ChangeSuppression
    {
        self.suppression_depth.set(self.suppression_depth.get() + 1);
        ChangeSuppression
        {
            depth: Rc::clone(&self.suppression_depth),
        }
    }

    pub fn set_input_provider<F>(&mut self, provider: F)
    where
        F: Fn(Entity, &InputQuery, &InputValue) -> Option<InputValue> + 'static,
    { self.input_provider = Some(Box::new(provider)); }

    pub fn clear_input_provider(&mut self)
    { self.input_provider = None; }

    pub fn query_input(
        &self,
        entity: Entity,
        query: &InputQuery,
        local_value: &InputValue,
    ) -> Option<InputValue>
    {
        self.input_provider
            .as_ref()
            .and_then(|p| p(entity, query, local_value))
    }

    fn tracking(&self) -> bool
    { self.suppression_depth.get() == 0 && self.change_listener.is_some() }

    fn mark_changed(&self, e: Entity, type_id: TypeId)
    {
        if self.tracking()
        { self.pending.borrow_mut().insert((e, type_id)); }
    }

    fn notify(&mut self, change: &Change<'_>)
    {
        if self.suppression_depth.get() != 0
        { return; }
        if let Some(listener) = self.change_listener.as_mut()
        { listener(change); }
    }

    fn pool<T: 'static>(&self) -> Option<&HashMap<Entity, RefCell<T>>>
    {
        self.pools
            .get(&TypeId::of::<T>())
            .map(|p| p.as_any().downcast_ref().expect("pool type mismatch"))
    }

    fn pool_mut<T: 'static>(&mut self) -> &mut HashMap<Entity, RefCell<T>>
    {
        self.pools
            .entry(TypeId::of::<T>())
            .or_insert_with(|| Box::new(HashMap::<Entity, RefCell<T>>::new()))
            .as_any_mut()
            .downcast_mut()
            .expect("pool type mismatch")
    }
}

#[cfg(test)]
mod tests
{
    use super::*;
    use std::cell::RefCell;

    #[derive(Debug, Clone, PartialEq)]
    struct Pos(i32);
    #[derive(Debug, Clone, PartialEq)]
    struct Vel(i32);

    type Log = Rc<RefCell<Vec<(ChangeKind, Entity, Option<i32>)>>>;

    fn listen(reg: &mut Registry) -> Log
    {
        let log: Log = Rc::default();
        let l        = Rc::clone(&log);
        reg.set_change_listener(move |c| {
            l.borrow_mut()
                .push((c.kind, c.entity, c.component_as::<Pos>().map(|p| p.0)));
        });
        log
    }

    #[test]
    fn add_get_each_destroy()
    {
        let mut reg = Registry::new();
        let a       = reg.create();
        let b       = reg.create();
        assert_ne!(a, NULL_ENTITY);
        assert_ne!(a, b);
        reg.add(a, Pos(1));
        reg.add(b, Pos(2));
        reg.add(b, Vel(5));
        assert!(reg.has::<Pos>(a));
        assert!(!reg.has::<Vel>(a));
        reg.get::<Pos>(a).0 += 10;
        assert_eq!(*reg.get_untracked::<Pos>(a), Pos(11));
        reg.each::<Pos, _>(|_, p| p.0 *= 2);
        assert_eq!(*reg.get_untracked::<Pos>(b), Pos(4));
        let mut ids = reg.entities_with::<Pos>();
        ids.sort();
        assert_eq!(ids, vec![a, b]);
        reg.destroy(b);
        assert!(!reg.has::<Pos>(b));
        assert!(!reg.has::<Vel>(b));
        assert_eq!(reg.entities_with::<Pos>(), vec![a]);
        assert!(reg.try_get::<Vel>(a).is_none());
    }

    #[test]
    fn mirrored_ids_and_remove()
    {
        let mut reg = Registry::new();
        reg.set_next_entity(100);
        assert_eq!(reg.create_with_id(7), 7);
        reg.add(7, Pos(1));
        assert_eq!(reg.create(), 100);
        assert_eq!(reg.remove::<Pos>(7), Some(Pos(1)));
        assert!(!reg.has::<Pos>(7));
        assert_eq!(reg.remove::<Pos>(7), None);
    }

    #[test]
    fn get_mut_disjoint_borrows()
    {
        let mut reg = Registry::new();
        let log     = listen(&mut reg);
        let a       = reg.create();
        let b       = reg.create();
        reg.add(a, Pos(1));
        reg.add(b, Pos(2));
        log.borrow_mut().clear();
        {
            let mut pa = reg.get_mut::<Pos>(a);
            let mut pb = reg.get_mut::<Pos>(b);
            std::mem::swap(&mut pa.0, &mut pb.0);
        }
        assert_eq!(*reg.get_untracked::<Pos>(a), Pos(2));
        assert!(reg.try_get_mut::<Vel>(a).is_none());
        reg.flush_changes();
        assert_eq!(
            *log.borrow(),
            vec![
                (ChangeKind::ComponentChanged, a, Some(2)),
                (ChangeKind::ComponentChanged, b, Some(1))
            ]
        );
    }

    #[test]
    #[should_panic(expected = "already borrowed")]
    fn get_mut_same_component_twice_panics()
    {
        let mut reg = Registry::new();
        let a       = reg.create();
        reg.add(a, Pos(1));
        let _p1 = reg.get_mut::<Pos>(a);
        let _p2 = reg.get_mut::<Pos>(a);
    }

    #[test]
    fn change_notifications()
    {
        let mut reg = Registry::new();
        let log     = listen(&mut reg);
        let e       = reg.create();
        reg.add(e, Pos(1));
        assert_eq!(
            *log.borrow(),
            vec![
                (ChangeKind::EntityCreated, e, None),
                (ChangeKind::ComponentChanged, e, Some(1))
            ]
        );
        log.borrow_mut().clear();

        // get marks changed; notification is deferred until the next flush.
        reg.get::<Pos>(e).0 = 8;
        assert!(log.borrow().is_empty());
        reg.flush_changes();
        assert_eq!(
            *log.borrow(),
            vec![(ChangeKind::ComponentChanged, e, Some(8))]
        );
        log.borrow_mut().clear();

        // get_untracked does not mark.
        reg.get_untracked_mut::<Pos>(e).0 = 9;
        reg.flush_changes();
        assert!(log.borrow().is_empty());

        reg.each::<Pos, _>(|_, p| p.0 = 3);
        assert_eq!(
            *log.borrow(),
            vec![(ChangeKind::ComponentChanged, e, Some(3))]
        );
        log.borrow_mut().clear();

        reg.destroy(e);
        assert_eq!(*log.borrow(), vec![(ChangeKind::EntityDestroyed, e, None)]);
    }

    #[test]
    fn suppression()
    {
        let mut reg = Registry::new();
        let log     = listen(&mut reg);
        {
            let _guard = reg.suppress_changes();
            let e      = reg.create();
            reg.add(e, Pos(1));
            reg.get::<Pos>(e).0 = 2;
            reg.flush_changes();
        }
        reg.flush_changes();
        assert!(log.borrow().is_empty());
        let e = reg.create();
        assert_eq!(*log.borrow(), vec![(ChangeKind::EntityCreated, e, None)]);
    }

    #[test]
    fn input_provider()
    {
        let mut reg = Registry::new();
        let q       = InputQuery
        {
            device: 1,
            action: 2,
            code:   3,
        };
        assert_eq!(reg.query_input(1, &q, &InputValue::default()), None);
        reg.set_input_provider(|e, q, local| {
            (q.code == 3).then(|| InputValue
            {
                button: true,
                x:      e as f32,
                y:      local.y,
            })
        });
        let v = reg.query_input(
            4,
            &q,
            &InputValue
            {
                y: 2.0,
                ..Default::default()
            },
        );
        assert_eq!(
            v,
            Some(InputValue {
                button: true,
                x:      4.0,
                y:      2.0,
            })
        );
    }
}
