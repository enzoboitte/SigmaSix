//! Custom YAML subset parser / emitter (port of `libs/yaml/src/Yaml.cpp`).
//!
//! Supported: block maps, block sequences (`- `), flow `[..]` / `{..}`,
//! single/double-quoted scalars, `#` comments, `---` / `...` markers.
//! Multi-line scalars (`|`, `>`) are rejected.

use crate::cipher;
use crate::node::{Node, NodeType};
use std::fmt;
use std::path::Path;

/// Parse error, displayed as `ligne N : message` like the C++ `yaml::Error`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error
{
    pub message: String,
    pub line:    i32,
}

impl Error
{
    fn new(message: impl Into<String>, line: i32) -> Self
    {
        Error
        {
            message: message.into(),
            line,
        }
    }
}

impl fmt::Display for Error
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        write!(f, "ligne {} : {}", self.line, self.message)
    }
}

impl std::error::Error for Error {}

type Result<T> = std::result::Result<T, Error>;

struct Line
{
    indent: usize,
    text:   Vec<u8>,
    number: i32,
}

fn is_trim_char(c: u8) -> bool
{
    c == b' ' || c == b'\t' || c == b'\r'
}

fn trim(s: &[u8]) -> &[u8]
{
    let Some(begin) = s.iter().position(|&c| !is_trim_char(c))
    else
    {
        return &[];
    };
    let end = s
        .iter()
        .rposition(|&c| !is_trim_char(c))
        .expect("non-empty");
    &s[begin..=end]
}

fn to_string(bytes: &[u8]) -> String
{
    String::from_utf8_lossy(bytes).into_owned()
}

fn opens_quote(s: &[u8], i: usize) -> bool
{
    if i == 0
    {
        return true;
    }
    matches!(s[i - 1], b' ' | b'[' | b'{' | b',' | b':' | b'-')
}

fn strip_comment(line: &[u8]) -> &[u8]
{
    let mut quote = 0u8;
    let mut i = 0;
    while i < line.len()
    {
        let c = line[i];
        if quote != 0
        {
            if quote == b'"' && c == b'\\'
            {
                i += 1;
            }
            else if c == quote
            {
                quote = 0;
            }
        }
        else if (c == b'"' || c == b'\'') && opens_quote(line, i)
        {
            quote = c;
        }
        else if c == b'#' && (i == 0 || line[i - 1] == b' ' || line[i - 1] == b'\t')
        {
            return &line[..i];
        }
        i += 1;
    }
    line
}

fn is_seq_item(text: &[u8]) -> bool
{
    text == b"-" || (text.len() > 1 && text[0] == b'-' && text[1] == b' ')
}

fn find_key_colon(text: &[u8]) -> Option<usize>
{
    if text.is_empty() || text[0] == b'[' || text[0] == b'{'
    {
        return None;
    }
    let mut quote = 0u8;
    let mut i = 0;
    while i < text.len()
    {
        let c = text[i];
        if quote != 0
        {
            if quote == b'"' && c == b'\\'
            {
                i += 1;
            }
            else if c == quote
            {
                quote = 0;
            }
        }
        else if (c == b'"' || c == b'\'') && i == 0
        {
            quote = c;
        }
        else if c == b':' && (i + 1 == text.len() || text[i + 1] == b' ')
        {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn append_utf8(out: &mut Vec<u8>, cp: u32)
{
    if cp < 0x80
    {
        out.push(cp as u8);
    }
    else if cp < 0x800
    {
        out.push((0xC0 | (cp >> 6)) as u8);
        out.push((0x80 | (cp & 0x3F)) as u8);
    }
    else if cp < 0x10000
    {
        out.push((0xE0 | (cp >> 12)) as u8);
        out.push((0x80 | ((cp >> 6) & 0x3F)) as u8);
        out.push((0x80 | (cp & 0x3F)) as u8);
    }
    else
    {
        out.push((0xF0 | (cp >> 18)) as u8);
        out.push((0x80 | ((cp >> 12) & 0x3F)) as u8);
        out.push((0x80 | ((cp >> 6) & 0x3F)) as u8);
        out.push((0x80 | (cp & 0x3F)) as u8);
    }
}

fn is_null_word(text: &[u8]) -> bool
{
    matches!(text, b"" | b"~" | b"null" | b"Null" | b"NULL")
}

/// Single-line values: scalars, "strings", [sequences], {maps}.
struct InlineParser<'a>
{
    text: &'a [u8],
    line: i32,
    pos:  usize,
}

impl<'a> InlineParser<'a>
{
    fn new(text: &'a [u8], line: i32) -> Self
    {
        InlineParser { text, line, pos: 0 }
    }

    fn parse_value(mut self) -> Result<Node>
    {
        let node = self.value(false)?;
        self.skip_spaces();
        if self.pos != self.text.len()
        {
            return Err(Error::new(
                "caractères inattendus après la valeur",
                self.line,
            ));
        }
        Ok(node)
    }

    fn parse_key(mut self) -> Result<String>
    {
        self.skip_spaces();
        if self.peek() != b'"' && self.peek() != b'\''
        {
            return Ok(to_string(trim(self.text)));
        }
        let key = self.quoted()?;
        self.skip_spaces();
        if self.pos != self.text.len()
        {
            return Err(Error::new("clé invalide", self.line));
        }
        Ok(to_string(&key))
    }

    fn peek(&self) -> u8
    {
        self.text.get(self.pos).copied().unwrap_or(0)
    }

    fn skip_spaces(&mut self)
    {
        while self.pos < self.text.len()
            && (self.text[self.pos] == b' ' || self.text[self.pos] == b'\t')
        {
            self.pos += 1;
        }
    }

    fn expect(&mut self, c: u8) -> Result<()>
    {
        self.skip_spaces();
        if self.peek() != c
        {
            return Err(Error::new(format!("'{}' attendu", c as char), self.line));
        }
        self.pos += 1;
        Ok(())
    }

    fn value(&mut self, in_flow: bool) -> Result<Node>
    {
        self.skip_spaces();
        match self.peek()
        {
            b'[' => self.flow_sequence(),
            b'{' => self.flow_map(),
            b'"' | b'\'' => Ok(Node::from(to_string(&self.quoted()?))),
            _ =>
            {
                let text = self.plain(in_flow, false);
                if is_null_word(text)
                {
                    Ok(Node::default())
                }
                else
                {
                    Ok(Node::from(to_string(text)))
                }
            }
        }
    }

    fn plain(&mut self, in_flow: bool, is_key: bool) -> &'a [u8]
    {
        let begin = self.pos;
        while self.pos < self.text.len()
        {
            let c = self.text[self.pos];
            if in_flow && (c == b',' || c == b']' || c == b'}')
            {
                break;
            }
            if is_key && c == b':'
            {
                break;
            }
            self.pos += 1;
        }
        trim(&self.text[begin..self.pos])
    }

    fn quoted(&mut self) -> Result<Vec<u8>>
    {
        let quote = self.text[self.pos];
        self.pos += 1;
        let mut out = Vec::new();
        while self.pos < self.text.len()
        {
            let c = self.text[self.pos];
            self.pos += 1;
            if quote == b'\''
            {
                if c != b'\''
                {
                    out.push(c);
                    continue;
                }
                if self.peek() != b'\''
                {
                    return Ok(out);
                }
                out.push(b'\'');
                self.pos += 1;
                continue;
            }
            if c == b'"'
            {
                return Ok(out);
            }
            if c != b'\\'
            {
                out.push(c);
                continue;
            }
            if self.pos >= self.text.len()
            {
                break;
            }
            let esc = self.text[self.pos];
            self.pos += 1;
            match esc
            {
                b'n' => out.push(b'\n'),
                b't' => out.push(b'\t'),
                b'r' => out.push(b'\r'),
                b'0' => out.push(0),
                b'u' =>
                {
                    if self.pos + 4 > self.text.len()
                    {
                        return Err(Error::new("séquence \\u invalide", self.line));
                    }
                    // Like std::stoul: leading hex digits, error if none.
                    let digits = &self.text[self.pos..self.pos + 4];
                    let n = digits.iter().take_while(|c| c.is_ascii_hexdigit()).count();
                    if n == 0
                    {
                        return Err(Error::new("séquence \\u invalide", self.line));
                    }
                    let cp =
                        u32::from_str_radix(std::str::from_utf8(&digits[..n]).expect("ascii"), 16)
                            .expect("hex digits");
                    append_utf8(&mut out, cp);
                    self.pos += 4;
                }
                other => out.push(other),
            }
        }
        Err(Error::new("chaîne non terminée", self.line))
    }

    fn flow_sequence(&mut self) -> Result<Node>
    {
        self.pos += 1;
        let mut seq = Node::sequence();
        self.skip_spaces();
        if self.peek() == b']'
        {
            self.pos += 1;
            return Ok(seq);
        }
        loop
        {
            seq.push(self.value(true)?);
            self.skip_spaces();
            if self.peek() == b','
            {
                self.pos += 1;
                continue;
            }
            self.expect(b']')?;
            return Ok(seq);
        }
    }

    fn flow_map(&mut self) -> Result<Node>
    {
        self.pos += 1;
        let mut map = Node::map();
        self.skip_spaces();
        if self.peek() == b'}'
        {
            self.pos += 1;
            return Ok(map);
        }
        loop
        {
            self.skip_spaces();
            let key = if self.peek() == b'"' || self.peek() == b'\''
            {
                self.quoted()?
            }
            else
            {
                self.plain(true, true).to_vec()
            };
            self.expect(b':')?;
            *map.entry(&to_string(&key)) = self.value(true)?;
            self.skip_spaces();
            if self.peek() == b','
            {
                self.pos += 1;
                continue;
            }
            self.expect(b'}')?;
            return Ok(map);
        }
    }
}

/// Indentation structure: maps, `- ` sequences, nesting.
struct BlockParser
{
    lines: Vec<Line>,
    idx:   usize,
}

impl BlockParser
{
    fn new(text: &[u8]) -> Result<Self>
    {
        let mut lines = Vec::new();
        let mut raws: Vec<&[u8]> = text.split(|&c| c == b'\n').collect();
        // std::getline does not yield an empty line after a trailing '\n'.
        if raws.last().is_some_and(|l| l.is_empty())
        {
            raws.pop();
        }
        for (i, raw) in raws.into_iter().enumerate()
        {
            let number = i as i32 + 1;
            let raw = if number == 1
            {
                raw.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(raw)
            }
            else
            {
                raw
            };
            let line = strip_comment(raw);
            let Some(indent) = line.iter().position(|&c| c != b' ')
            else
            {
                continue;
            };
            if line[indent] == b'\t'
            {
                return Err(Error::new(
                    "tabulation interdite dans l'indentation",
                    number,
                ));
            }
            let content = trim(&line[indent..]);
            if content.is_empty() || (indent == 0 && (content == b"---" || content == b"..."))
            {
                continue;
            }
            lines.push(Line
            {
                indent,
                text: content.to_vec(),
                number,
            });
        }
        Ok(BlockParser { lines, idx: 0 })
    }

    fn parse(mut self) -> Result<Node>
    {
        if self.lines.is_empty()
        {
            return Ok(Node::default());
        }
        let root = self.block(self.lines[0].indent)?;
        if self.idx < self.lines.len()
        {
            return Err(Error::new(
                "indentation incohérente",
                self.lines[self.idx].number,
            ));
        }
        Ok(root)
    }

    fn block(&mut self, indent: usize) -> Result<Node>
    {
        let line = &self.lines[self.idx];
        if is_seq_item(&line.text)
        {
            return self.sequence(indent);
        }
        if find_key_colon(&line.text).is_some()
        {
            return self.map(indent);
        }
        self.idx += 1;
        let line = &self.lines[self.idx - 1];
        InlineParser::new(&line.text, line.number).parse_value()
    }

    fn nested(&mut self, parent_indent: usize, allow_same_indent_seq: bool) -> Result<Node>
    {
        let Some(next) = self.lines.get(self.idx)
        else
        {
            return Ok(Node::default());
        };
        if next.indent > parent_indent
        {
            return self.block(next.indent);
        }
        if allow_same_indent_seq && next.indent == parent_indent && is_seq_item(&next.text)
        {
            return self.sequence(parent_indent);
        }
        Ok(Node::default())
    }

    fn sequence(&mut self, indent: usize) -> Result<Node>
    {
        let mut seq = Node::sequence();
        while self.idx < self.lines.len()
        {
            let line = &self.lines[self.idx];
            if line.indent < indent || !is_seq_item(&line.text)
            {
                break;
            }
            if line.indent > indent
            {
                return Err(Error::new("indentation inattendue", line.number));
            }

            let Some(start) = line
                .text
                .iter()
                .skip(1)
                .position(|&c| c != b' ')
                .map(|p| p + 1)
            else
            {
                self.idx += 1;
                seq.push(self.nested(indent, false)?);
                continue;
            };
            let content = &line.text[start..];
            if is_seq_item(content) || find_key_colon(content).is_some()
            {
                let content = content.to_vec();
                let line = &mut self.lines[self.idx];
                line.indent = indent + start;
                line.text = content;
                let new_indent = line.indent;
                seq.push(self.block(new_indent)?);
                continue;
            }
            let node = InlineParser::new(content, line.number).parse_value()?;
            self.idx += 1;
            seq.push(node);
        }
        Ok(seq)
    }

    fn map(&mut self, indent: usize) -> Result<Node>
    {
        let mut result = Node::map();
        while self.idx < self.lines.len()
        {
            let line = &self.lines[self.idx];
            if line.indent < indent || is_seq_item(&line.text)
            {
                break;
            }
            if line.indent > indent
            {
                return Err(Error::new("indentation inattendue", line.number));
            }

            let Some(colon) = find_key_colon(&line.text)
            else
            {
                return Err(Error::new("'clé: valeur' attendu", line.number));
            };
            let number = line.number;
            let key = InlineParser::new(&line.text[..colon], number).parse_key()?;
            let rest = trim(&line.text[colon + 1..]).to_vec();
            if result.has(&key)
            {
                return Err(Error::new(format!("clé dupliquée '{key}'"), number));
            }
            self.idx += 1;

            let value = if rest.is_empty()
            {
                self.nested(indent, true)?
            }
            else if rest[0] == b'|' || rest[0] == b'>'
            {
                return Err(Error::new("scalaires multilignes non supportés", number));
            }
            else
            {
                InlineParser::new(&rest, number).parse_value()?
            };
            *result.entry(&key) = value;
        }
        Ok(result)
    }
}

fn needs_quotes(v: &str) -> bool
{
    let b = v.as_bytes();
    if b.is_empty() || v == "~" || v == "null" || v == "-"
    {
        return true;
    }
    if b[0] == b' ' || b[b.len() - 1] == b' ' || b[b.len() - 1] == b':'
    {
        return true;
    }
    if b.len() > 1 && b[0] == b'-' && b[1] == b' '
    {
        return true;
    }
    if b"?:,[]{}#&*!|>'\"%@`".contains(&b[0])
    {
        return true;
    }
    if b.iter().any(|&c| c < 0x20 || b",[]{}\"".contains(&c))
    {
        return true;
    }
    v.contains(": ") || v.contains(" #")
}

fn quote(v: &str) -> String
{
    if !needs_quotes(v)
    {
        return v.to_string();
    }
    let mut out = String::with_capacity(v.len() + 2);
    out.push('"');
    for c in v.chars()
    {
        match c
        {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn is_inline(node: &Node) -> bool
{
    if node.is_null() || node.is_scalar() || node.size() == 0
    {
        return true;
    }
    if node.is_map()
    {
        return false;
    }
    let mut length = 0;
    for item in node.items()
    {
        if !item.is_scalar() && !item.is_null()
        {
            return false;
        }
        length += item.raw().len() + 2;
    }
    length <= 80
}

fn inline_text(node: &Node) -> String
{
    match node.node_type()
    {
        NodeType::Null => "~".to_string(),
        NodeType::Scalar => quote(node.raw()),
        NodeType::Map => "{}".to_string(),
        NodeType::Sequence =>
        {
            let parts: Vec<String> = node.items().iter().map(inline_text).collect();
            format!("[{}]", parts.join(", "))
        }
    }
}

fn dump_node(node: &Node, indent: usize, out: &mut String)
{
    let pad = " ".repeat(indent);
    if node.is_map()
    {
        for (key, child) in node.keys().iter().zip(node.items())
        {
            out.push_str(&pad);
            out.push_str(&quote(key));
            out.push(':');
            if is_inline(child)
            {
                out.push(' ');
                out.push_str(&inline_text(child));
                out.push('\n');
            }
            else
            {
                out.push('\n');
                dump_node(child, indent + 2, out);
            }
        }
    }
    else if node.is_sequence()
    {
        for item in node.items()
        {
            if is_inline(item)
            {
                out.push_str(&pad);
                out.push_str("- ");
                out.push_str(&inline_text(item));
                out.push('\n');
                continue;
            }
            let mut child = String::new();
            dump_node(item, indent + 2, &mut child);
            out.push_str(&pad);
            out.push_str("- ");
            out.push_str(&child[(indent + 2).min(child.len())..]);
        }
    }
    else
    {
        out.push_str(&pad);
        out.push_str(&inline_text(node));
        out.push('\n');
    }
}

/// Parses YAML text into a [`Node`] tree.
pub fn parse(text: &str) -> Result<Node>
{
    parse_bytes(text.as_bytes())
}

/// Parses raw bytes (invalid UTF-8 inside scalars is replaced lossily).
pub fn parse_bytes(text: &[u8]) -> Result<Node>
{
    BlockParser::new(text)?.parse()
}

/// Serializes a node tree to YAML text (re-parsable by [`parse`]).
pub fn dump(node: &Node) -> String
{
    let mut out = String::new();
    dump_node(node, 0, &mut out);
    out
}

/// Loads a YAML file, transparently decrypting `SSYE` files with the global key.
/// Error messages match the C++ `yaml::loadFile`.
pub fn load_file(path: impl AsRef<Path>) -> std::result::Result<Node, String>
{
    let path = path.as_ref();
    let display = path.display();
    let mut data = std::fs::read(path).map_err(|_| format!("impossible d'ouvrir {display}"))?;
    if cipher::is_encrypted(&data)
    {
        data = cipher::decrypt(&data).ok_or_else(|| {
            format!("déchiffrement impossible (clé invalide ou fichier corrompu) : {display}")
        })?;
    }
    parse_bytes(&data).map_err(|e| format!("{display} : {e}"))
}

/// Writes a node as YAML, optionally encrypted with the global key.
pub fn save_file(
    path: impl AsRef<Path>,
    node: &Node,
    encrypted: bool,
) -> std::result::Result<(), String>
{
    let path = path.as_ref();
    let text = dump(node);
    let data = if encrypted
    {
        cipher::encrypt(text.as_bytes())
    }
    else
    {
        text.into_bytes()
    };
    std::fs::write(path, data).map_err(|_| format!("impossible d'écrire {}", path.display()))
}

#[cfg(test)]
mod tests
{
    use super::*;
    use std::path::PathBuf;

    fn asset(rel: &str) -> PathBuf
    {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets")
            .join(rel)
    }

    #[test]
    fn parses_config_asset()
    {
        let text = "# Configuration du jeu (chiffrée au build comme les autres .yml)\n\
Debug:\n  LogLvl: 0\n  ShowFps: 1\nWindow:\n  Width: 800\n  Height: 600\n  Title: \"Sigmasix\"\n  Fps: 60\nAudio:\n  Volume: 80\n";
        let n = parse(text).unwrap();
        assert_eq!(n.keys(), ["Debug", "Window", "Audio"]);
        assert_eq!(n["Window"]["Width"].as_int(), 800);
        assert_eq!(n["Window"]["Title"].as_string(), "Sigmasix");
        assert!(n["Debug"]["ShowFps"].as_bool());
        assert_eq!(n["Audio"]["Volume"].as_int(), 80);

        let file = load_file(asset("config.yml")).unwrap();
        assert!(file["Window"]["Width"].is_scalar());
    }

    #[test]
    fn parses_ui_like_content()
    {
        let text = "Screen:\n  Size: [800, 600]\n  Scale: Fit\nTheme:\n  Label:\n    TextColor: \"#feffff\" # comment\n    Align: Center\nElements:\n  - Type: Button\n    Text: QUITTER\n    Position: [0, 340]\n  - Type: Label\n    Text: 'it''s'\n    Extra: {a: 1, \"b c\": [x, ~]}\n";
        let n = parse(text).unwrap();
        assert_eq!(n["Screen"]["Size"].as_floats(), vec![800.0, 600.0]);
        assert_eq!(n["Theme"]["Label"]["TextColor"].as_string(), "#feffff");
        let els = &n["Elements"];
        assert_eq!(els.size(), 2);
        assert_eq!(els[0]["Text"].as_string(), "QUITTER");
        assert_eq!(els[0]["Position"][1].as_int(), 340);
        assert_eq!(els[1]["Text"].as_string(), "it's");
        assert_eq!(els[1]["Extra"]["a"].as_int(), 1);
        assert!(els[1]["Extra"]["b c"][1].is_null());

        for name in ["ui/pause_menu.yml", "ui/styles.yml"]
        {
            let file = load_file(asset(name)).unwrap();
            assert!(file.is_map(), "{name}");
        }
    }

    #[test]
    fn sequences_at_same_indent_and_nested()
    {
        let n = parse("list:\n- a\n- - b\n  - c\n-\n  k: v\n").unwrap();
        let l = &n["list"];
        assert_eq!(l[0].as_string(), "a");
        assert_eq!(l[1].as_strings(), ["b", "c"]);
        assert_eq!(l[2]["k"].as_string(), "v");
    }

    #[test]
    fn escapes_and_errors()
    {
        let n = parse("s: \"a\\n\\u00e9\\\"\"").unwrap();
        assert_eq!(n["s"].as_string(), "a\né\"");
        assert_eq!(
            parse("a: 1\na: 2").unwrap_err().to_string(),
            "ligne 2 : clé dupliquée 'a'"
        );
        assert_eq!(parse("a: |\n  x").unwrap_err().line, 1);
        assert!(parse("a: \"open").is_err());
        assert!(parse("a:\n\tb: 1").is_err());
        assert!(parse("a: [1, 2").is_err());
        assert!(parse("").unwrap().is_null());
    }

    #[test]
    fn dump_roundtrip()
    {
        let mut n = Node::map();
        n["name"] = "Sigma: six".into();
        n["color"] = "#fff".into();
        n["size"] = vec_node(&["1", "2"]);
        n["empty"] = Node::default();
        n["sub"]["x"] = 1.5f64.into();
        n["items"].push(Node::map())["k"] = "v".into();
        n["items"].push("plain");
        let text = dump(&n);
        assert_eq!(
            text,
            "name: \"Sigma: six\"\ncolor: \"#fff\"\nsize: [1, 2]\nempty: ~\nsub:\n  x: 1.5\nitems:\n  - k: v\n  - plain\n"
        );
        assert_eq!(parse(&text).unwrap(), n);
    }

    fn vec_node(items: &[&str]) -> Node
    {
        let mut s = Node::sequence();
        for i in items
        {
            s.push(*i);
        }
        s
    }

    #[test]
    fn save_and_load_encrypted()
    {
        let dir = std::env::temp_dir().join(format!("sigma_yaml_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut n = Node::map();
        n["a"]["b"] = "c".into();
        for encrypted in [false, true]
        {
            let path = dir.join(format!("t{encrypted}.yml"));
            save_file(&path, &n, encrypted).unwrap();
            assert_eq!(
                cipher::is_encrypted(&std::fs::read(&path).unwrap()),
                encrypted
            );
            assert_eq!(load_file(&path).unwrap(), n);
        }
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(load_file(dir.join("missing.yml"))
            .unwrap_err()
            .starts_with("impossible d'ouvrir"));
    }
}
