//! Dynamic YAML node: scalar (raw text), sequence or ordered map.

use std::ops::{Index, IndexMut};

/// Kind of a [`Node`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum NodeType
{
    #[default]
    Null,
    Scalar,
    Sequence,
    Map,
}

/// YAML node: scalar (raw text), sequence or insertion-ordered map.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Node
{
    node_type: NodeType,
    value:     String,
    keys:      Vec<String>,
    items:     Vec<Node>,
}

static NULL_NODE: Node = Node
{
    node_type: NodeType::Null,
    value:     String::new(),
    keys:      Vec::new(),
    items:     Vec::new(),
};

/// Formats like C++ `ostream` with `precision(9)` (i.e. `%.9g`).
pub(crate) fn format_double(value: f64) -> String
{
    const PRECISION: i32 = 9;
    if value.is_nan()
    {
        return if value.is_sign_negative()
        {
            "-nan".into()
        }
        else
        {
            "nan".into()
        };
    }
    if value.is_infinite()
    {
        return if value < 0.0
        {
            "-inf".into()
        }
        else
        {
            "inf".into()
        };
    }
    if value == 0.0
    {
        return if value.is_sign_negative()
        {
            "-0".into()
        }
        else
        {
            "0".into()
        };
    }
    let sci = format!("{:.*e}", (PRECISION - 1) as usize, value);
    let (mantissa, exp) = sci.split_once('e').expect("exponent");
    let exp: i32 = exp.parse().expect("exponent value");
    if exp < -4 || exp >= PRECISION
    {
        let mantissa = trim_fraction(mantissa);
        let sign = if exp < 0 { '-' } else { '+' };
        format!("{mantissa}e{sign}{:02}", exp.abs())
    }
    else
    {
        let decimals = (PRECISION - 1 - exp) as usize;
        trim_fraction(&format!("{value:.decimals$}")).to_string()
    }
}

fn trim_fraction(s: &str) -> &str
{
    if s.contains('.')
    {
        s.trim_end_matches('0').trim_end_matches('.')
    }
    else
    {
        s
    }
}

impl Node
{
    fn scalar(value: String) -> Self
    {
        Node
        {
            node_type: NodeType::Scalar,
            value,
            ..Default::default()
        }
    }

    /// Empty map node.
    pub fn map() -> Self
    {
        Node
        {
            node_type: NodeType::Map,
            ..Default::default()
        }
    }

    /// Empty sequence node.
    pub fn sequence() -> Self
    {
        Node
        {
            node_type: NodeType::Sequence,
            ..Default::default()
        }
    }

    /// Shared immutable null node.
    pub fn null() -> &'static Node
    {
        &NULL_NODE
    }

    pub fn node_type(&self) -> NodeType
    {
        self.node_type
    }
    pub fn is_null(&self) -> bool
    {
        self.node_type == NodeType::Null
    }
    pub fn is_scalar(&self) -> bool
    {
        self.node_type == NodeType::Scalar
    }
    pub fn is_sequence(&self) -> bool
    {
        self.node_type == NodeType::Sequence
    }
    pub fn is_map(&self) -> bool
    {
        self.node_type == NodeType::Map
    }
    pub fn size(&self) -> usize
    {
        self.items.len()
    }

    pub fn has(&self, key: &str) -> bool
    {
        self.find(key).is_some()
    }

    fn key_index(&self, key: &str) -> Option<usize>
    {
        self.keys.iter().position(|k| k == key)
    }

    /// Child of a map by key (`None` if not a map or key missing).
    pub fn find(&self, key: &str) -> Option<&Node>
    {
        if self.node_type != NodeType::Map
        {
            return None;
        }
        self.key_index(key).map(|i| &self.items[i])
    }

    pub fn find_mut(&mut self, key: &str) -> Option<&mut Node>
    {
        if self.node_type != NodeType::Map
        {
            return None;
        }
        self.key_index(key).map(move |i| &mut self.items[i])
    }

    /// Removes a key; returns whether it existed.
    pub fn remove(&mut self, key: &str) -> bool
    {
        match self.key_index(key)
        {
            Some(i) =>
            {
                self.items.remove(i);
                self.keys.remove(i);
                true
            }
            None => false,
        }
    }

    /// Mutable access by key, inserting a null child if missing.
    /// A null node becomes a map. Panics if the node is not a map.
    pub fn entry(&mut self, key: &str) -> &mut Node
    {
        if self.node_type == NodeType::Null
        {
            self.node_type = NodeType::Map;
        }
        if self.node_type != NodeType::Map
        {
            panic!("yaml::Node : accès par clé sur un noeud qui n'est pas une map");
        }
        let i = match self.key_index(key)
        {
            Some(i) => i,
            None =>
            {
                self.keys.push(key.to_string());
                self.items.push(Node::default());
                self.items.len() - 1
            }
        };
        &mut self.items[i]
    }

    /// Read-only access by key (null node if missing).
    pub fn get(&self, key: &str) -> &Node
    {
        self.find(key).unwrap_or(Node::null())
    }

    /// Read-only access by index (null node if out of range or not a sequence).
    pub fn at(&self, index: usize) -> &Node
    {
        if self.node_type == NodeType::Sequence && index < self.items.len()
        {
            &self.items[index]
        }
        else
        {
            Node::null()
        }
    }

    /// Mutable access by index, growing the sequence as needed.
    /// A null node becomes a sequence. Panics if the node is not a sequence.
    pub fn at_mut(&mut self, index: usize) -> &mut Node
    {
        if self.node_type == NodeType::Null
        {
            self.node_type = NodeType::Sequence;
        }
        if self.node_type != NodeType::Sequence
        {
            panic!("yaml::Node : accès par index sur un noeud qui n'est pas une séquence");
        }
        if index >= self.items.len()
        {
            self.items.resize_with(index + 1, Node::default);
        }
        &mut self.items[index]
    }

    /// Appends to a sequence (a null node becomes a sequence). Panics otherwise.
    pub fn push(&mut self, node: impl Into<Node>) -> &mut Node
    {
        if self.node_type == NodeType::Null
        {
            self.node_type = NodeType::Sequence;
        }
        if self.node_type != NodeType::Sequence
        {
            panic!("yaml::Node : push sur un noeud qui n'est pas une séquence");
        }
        self.items.push(node.into());
        self.items.last_mut().expect("just pushed")
    }

    /// Resets to a null node.
    pub fn clear(&mut self)
    {
        self.node_type = NodeType::Null;
        self.value.clear();
        self.keys.clear();
        self.items.clear();
    }

    /// Raw scalar text.
    pub fn raw(&self) -> &str
    {
        &self.value
    }

    pub fn as_string_or(&self, def: &str) -> String
    {
        if self.is_scalar()
        {
            self.value.clone()
        }
        else
        {
            def.to_string()
        }
    }
    pub fn as_string(&self) -> String
    {
        self.as_string_or("")
    }

    pub fn as_int_or(&self, def: i64) -> i64
    {
        if !self.is_scalar() || self.value.is_empty()
        {
            return def;
        }
        let s = self.value.strip_prefix('+').unwrap_or(&self.value);
        if !s.starts_with('+')
        {
            if let Ok(v) = s.parse::<i64>()
            {
                return v;
            }
        }
        self.as_double_or(def as f64) as i64
    }
    pub fn as_int(&self) -> i64
    {
        self.as_int_or(0)
    }

    pub fn as_double_or(&self, def: f64) -> f64
    {
        if !self.is_scalar() || self.value.is_empty()
        {
            return def;
        }
        // strtod skips leading whitespace; the whole remainder must parse.
        self.value
            .trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c'])
            .parse::<f64>()
            .unwrap_or(def)
    }
    pub fn as_double(&self) -> f64
    {
        self.as_double_or(0.0)
    }

    pub fn as_float_or(&self, def: f32) -> f32
    {
        self.as_double_or(def as f64) as f32
    }
    pub fn as_float(&self) -> f32
    {
        self.as_float_or(0.0)
    }

    pub fn as_bool_or(&self, def: bool) -> bool
    {
        if !self.is_scalar()
        {
            return def;
        }
        match self.value.to_ascii_lowercase().as_str()
        {
            "true" | "yes" | "on" | "1" => true,
            "false" | "no" | "off" | "0" => false,
            _ => def,
        }
    }
    pub fn as_bool(&self) -> bool
    {
        self.as_bool_or(false)
    }

    /// Scalar → one element; sequence → each item as string; else empty.
    pub fn as_strings(&self) -> Vec<String>
    {
        match self.node_type
        {
            NodeType::Scalar => vec![self.value.clone()],
            NodeType::Sequence => self.items.iter().map(Node::as_string).collect(),
            _ => Vec::new(),
        }
    }

    /// Scalar → one element; sequence → each item as float; else empty.
    pub fn as_floats(&self) -> Vec<f32>
    {
        match self.node_type
        {
            NodeType::Scalar => vec![self.as_float()],
            NodeType::Sequence => self.items.iter().map(Node::as_float).collect(),
            _ => Vec::new(),
        }
    }

    /// Map keys, in insertion order.
    pub fn keys(&self) -> &[String]
    {
        &self.keys
    }
    /// Children (map values or sequence items).
    pub fn items(&self) -> &[Node]
    {
        &self.items
    }
    pub fn items_mut(&mut self) -> &mut Vec<Node>
    {
        &mut self.items
    }
}

impl From<&str> for Node
{
    fn from(v: &str) -> Self
    {
        Node::scalar(v.to_string())
    }
}
impl From<String> for Node
{
    fn from(v: String) -> Self
    {
        Node::scalar(v)
    }
}
impl From<&String> for Node
{
    fn from(v: &String) -> Self
    {
        Node::scalar(v.clone())
    }
}
impl From<bool> for Node
{
    fn from(v: bool) -> Self
    {
        Node::scalar(if v { "true" } else { "false" }.to_string())
    }
}
impl From<i32> for Node
{
    fn from(v: i32) -> Self
    {
        Node::scalar(v.to_string())
    }
}
impl From<i64> for Node
{
    fn from(v: i64) -> Self
    {
        Node::scalar(v.to_string())
    }
}
impl From<f32> for Node
{
    fn from(v: f32) -> Self
    {
        Node::scalar(format_double(v as f64))
    }
}
impl From<f64> for Node
{
    fn from(v: f64) -> Self
    {
        Node::scalar(format_double(v))
    }
}

impl Index<&str> for Node
{
    type Output = Node;
    fn index(&self, key: &str) -> &Node
    {
        self.get(key)
    }
}
impl IndexMut<&str> for Node
{
    fn index_mut(&mut self, key: &str) -> &mut Node
    {
        self.entry(key)
    }
}
impl Index<usize> for Node
{
    type Output = Node;
    fn index(&self, index: usize) -> &Node
    {
        self.at(index)
    }
}
impl IndexMut<usize> for Node
{
    fn index_mut(&mut self, index: usize) -> &mut Node
    {
        self.at_mut(index)
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn map_access_preserves_order_and_autovivifies()
    {
        let mut n = Node::default();
        n["b"] = 1.into();
        n["a"]["x"] = "hi".into();
        assert!(n.is_map());
        assert_eq!(n.keys(), ["b", "a"]);
        assert_eq!(n["a"]["x"].as_string(), "hi");
        assert!(n["missing"].is_null());
        assert!(n.remove("b"));
        assert!(!n.remove("b"));
        assert_eq!(n.size(), 1);
    }

    #[test]
    fn sequence_access_and_push()
    {
        let mut n = Node::default();
        n[2] = 5.into();
        assert!(n.is_sequence());
        assert_eq!(n.size(), 3);
        assert!(n[0].is_null());
        n.push(1.5f32);
        assert_eq!(n.as_floats(), vec![0.0, 0.0, 5.0, 1.5]);
        assert!(n[99].is_null());
    }

    #[test]
    #[should_panic]
    fn key_on_sequence_panics()
    {
        let mut n = Node::sequence();
        n["k"] = 1.into();
    }

    #[test]
    fn scalar_conversions()
    {
        assert_eq!(Node::from("+42").as_int(), 42);
        assert_eq!(Node::from("++42").as_int_or(7), 7);
        assert_eq!(Node::from("3.9").as_int(), 3);
        assert_eq!(Node::from("abc").as_int_or(-1), -1);
        assert_eq!(Node::from(" 2.5").as_double(), 2.5);
        assert!(Node::from("YES").as_bool());
        assert!(!Node::from("off").as_bool_or(true));
        assert!(Node::from("maybe").as_bool_or(true));
        assert_eq!(Node::map().as_string_or("d"), "d");
    }

    #[test]
    fn double_formatting_matches_precision_9()
    {
        assert_eq!(Node::from(0.1f32).raw(), "0.100000001");
        assert_eq!(Node::from(0.1f64).raw(), "0.1");
        assert_eq!(Node::from(1.0f64).raw(), "1");
        assert_eq!(Node::from(-2.5f64).raw(), "-2.5");
        assert_eq!(Node::from(1e9f64).raw(), "1e+09");
        assert_eq!(Node::from(123456789.0f64).raw(), "123456789");
        assert_eq!(Node::from(0.0001f64).raw(), "0.0001");
        assert_eq!(Node::from(0.00001f64).raw(), "1e-05");
        assert_eq!(Node::from(1.5e100f64).raw(), "1.5e+100");
        assert_eq!(Node::from(true).raw(), "true");
    }
}
