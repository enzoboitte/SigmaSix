#pragma once
#include <functional>
#include <memory>
#include <optional>
#include <cstdint>
#include <typeindex>
#include <unordered_map>
#include <unordered_set>
#include <vector>
#include <utility>
#include <SigmaSix/ecs/Entity.hpp>

// Registry ECS minimal : crée des entités et stocke des composants par type.
class Registry {
public:
    struct Change {
        enum class Type { EntityCreated, EntityDestroyed, ComponentChanged };

        Type type;
        Entity entity;
        std::type_index componentType{typeid(void)};
        const void* component = nullptr;
    };
    using ChangeListener = std::function<void(const Change&)>;

    struct InputQuery {
        std::uint8_t device;
        std::uint8_t action;
        std::int32_t code;

        bool operator==(const InputQuery& other) const {
            return device == other.device && action == other.action &&
                   code == other.code;
        }
    };
    struct InputValue {
        bool button = false;
        float x = 0.f;
        float y = 0.f;
    };
    using InputProvider = std::function<std::optional<InputValue>(
        Entity, const InputQuery&, const InputValue&)>;

    class ChangeSuppression {
    public:
        explicit ChangeSuppression(Registry& registry) : registry_(registry)
        {
            ++registry_.m_suppressionDepth;
        }
        ChangeSuppression(const ChangeSuppression&) = delete;
        ChangeSuppression& operator=(const ChangeSuppression&) = delete;
        ~ChangeSuppression() { --registry_.m_suppressionDepth; }

    private:
        Registry& registry_;
    };

    Entity create() {
        flushChanges();
        const Entity entity = m_next++;
        notify({Change::Type::EntityCreated, entity});
        return entity;
    }

    void destroy(Entity e) {
        flushChanges();
        notify({Change::Type::EntityDestroyed, e});
        for (auto& [_, pool] : m_pools) pool->remove(e);
    }

    template <typename T, typename... Args>
    T& add(Entity e, Args&&... args) {
        flushChanges();
        T& component = pool<T>().data[e] = T{std::forward<Args>(args)...};
        markChanged(e, typeid(T));
        flushChanges();
        return component;
    }

    template <typename T>
    bool has(Entity e) {
        flushChanges();
        return pool<T>().data.count(e) > 0;
    }

    template <typename T>
    T& get(Entity e) {
        flushChanges();
        T& component = pool<T>().data.at(e);
        markChanged(e, typeid(T));
        return component;
    }

    // Appelle fn(Entity, T&) pour chaque entité possédant T.
    template <typename T, typename Fn>
    void each(Fn&& fn) {
        flushChanges();
        auto& components = pool<T>().data;
        for (auto& [e, c] : components) {
            fn(e, c);
            markChanged(e, typeid(T));
        }
        flushChanges();
    }

    void setChangeListener(ChangeListener listener) {
        flushChanges();
        m_changeListener = std::move(listener);
    }

    void flushChanges() {
        if (m_suppressionDepth != 0 || m_flushingChanges || !m_changeListener)
            return;

        m_flushingChanges = true;
        struct FlushGuard {
            bool& flushing;
            ~FlushGuard() { flushing = false; }
        } guard{m_flushingChanges};
        const auto pending = std::move(m_pendingChanges);
        m_pendingChanges.clear();
        for (const auto& change : pending) {
            const auto pool = m_pools.find(change.componentType);
            if (pool == m_pools.end())
                continue;
            const void* component = pool->second->component(change.entity);
            if (component)
                m_changeListener({Change::Type::ComponentChanged, change.entity,
                                  change.componentType, component});
        }
    }

    ChangeSuppression suppressChanges() { return ChangeSuppression(*this); }

    void setInputProvider(InputProvider provider)
    {
        m_inputProvider = std::move(provider);
    }

    std::optional<InputValue> queryInput(
        Entity entity, const InputQuery& query, const InputValue& localValue) const
    {
        if (!m_inputProvider)
            return std::nullopt;
        return m_inputProvider(entity, query, localValue);
    }

    template <typename T>
    T& getUntracked(Entity e) {
        return pool<T>().data.at(e);
    }

private:
    struct PendingChange {
        Entity entity;
        std::type_index componentType;

        bool operator==(const PendingChange& other) const {
            return entity == other.entity && componentType == other.componentType;
        }
    };
    struct PendingChangeHash {
        std::size_t operator()(const PendingChange& change) const {
            return std::hash<Entity>{}(change.entity) ^
                   (change.componentType.hash_code() << 1);
        }
    };

    struct IPool {
        virtual ~IPool() = default;
        virtual void remove(Entity) = 0;
        virtual const void* component(Entity) const = 0;
    };
    template <typename T>
    struct Pool : IPool {
        std::unordered_map<Entity, T> data;
        void remove(Entity e) override { data.erase(e); }
        const void* component(Entity e) const override {
            const auto it = data.find(e);
            return it == data.end() ? nullptr : &it->second;
        }
    };

    void markChanged(Entity entity, std::type_index componentType) {
        if (m_suppressionDepth == 0 && m_changeListener)
            m_pendingChanges.insert({entity, componentType});
    }

    void notify(const Change& change) {
        if (m_suppressionDepth == 0 && m_changeListener)
            m_changeListener(change);
    }

    template <typename T>
    Pool<T>& pool() {
        auto& p = m_pools[std::type_index(typeid(T))];
        if (!p) p = std::make_unique<Pool<T>>();
        return static_cast<Pool<T>&>(*p);
    }

    Entity m_next = 1;
    std::unordered_map<std::type_index, std::unique_ptr<IPool>> m_pools;
    ChangeListener m_changeListener;
    InputProvider m_inputProvider;
    std::unordered_set<PendingChange, PendingChangeHash> m_pendingChanges;
    std::size_t m_suppressionDepth = 0;
    bool m_flushingChanges = false;
};
