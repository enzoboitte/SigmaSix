//! Aligne les `=` des `let`, `const`/`static` et affectations simples
//! écrits sur des lignes consécutives de même indentation.

use std::{env, fs, io, path::Path};

struct Assignment<'a>
{
    indent: &'a str,
    lhs:    &'a str,
    rhs:    &'a str,
}

fn strip_visibility(s: &str) -> &str
{
    let Some(rest) = s.strip_prefix("pub")
    else
    {
        return s;
    };
    if let Some(rest) = rest.strip_prefix(' ')
    {
        return rest.trim_start();
    }
    if rest.starts_with('(')
    {
        if let Some(end) = rest.find(')')
        {
            return rest[end + 1..].trim_start();
        }
    }
    s
}

/// Position du premier `=` d'affectation (ni `==`, `<=`, `+=`, `=>`, ...).
fn find_eq(s: &str) -> Option<usize>
{
    let b = s.as_bytes();
    (0..b.len()).find(|&i| {
        b[i] == b'='
            && (i == 0 || !b"=!<>+-*/%&|^".contains(&b[i - 1]))
            && b.get(i + 1).map_or(true, |c| *c != b'=' && *c != b'>')
    })
}

fn parse(line: &str) -> Option<Assignment<'_>>
{
    let body = line.trim_start();
    let indent = &line[..line.len() - body.len()];
    if body.starts_with("//")
    {
        return None;
    }
    let decl = strip_visibility(body);
    let is_decl =
        body.starts_with("let ") || decl.starts_with("const ") || decl.starts_with("static ");

    let eq = find_eq(body)?;
    let lhs = body[..eq].trim_end();
    let rhs = body[eq + 1..].trim_start();
    if lhs.is_empty() || rhs.is_empty() || lhs.contains('"') || lhs.contains('\'')
    {
        return None;
    }
    if !is_decl
    {
        let place = lhs
            .chars()
            .all(|c| c.is_alphanumeric() || "_.[]*:".contains(c));
        if !place || !rhs.ends_with(';')
        {
            return None;
        }
    }
    Some(Assignment { indent, lhs, rhs })
}

fn align(src: &str) -> String
{
    let lines: Vec<&str> = src.split('\n').collect();
    let mut out = Vec::with_capacity(lines.len());
    let mut i = 0;
    while i < lines.len()
    {
        let (text, cr) = match lines[i].strip_suffix('\r')
        {
            Some(t) => (t, "\r"),
            None => (lines[i], ""),
        };
        let Some(first) = parse(text)
        else
        {
            out.push(lines[i].to_string());
            i += 1;
            continue;
        };
        let mut group = vec![(first, cr)];
        let mut j = i + 1;
        while j < lines.len()
        {
            let (text, cr) = match lines[j].strip_suffix('\r')
            {
                Some(t) => (t, "\r"),
                None => (lines[j], ""),
            };
            match parse(text)
            {
                Some(a) if a.indent == group[0].0.indent => group.push((a, cr)),
                _ => break,
            }
            j += 1;
        }
        let width = group.iter().map(|(a, _)| a.lhs.chars().count()).max().unwrap_or(0);
        for (a, cr) in group
        {
            let pad = width - a.lhs.chars().count();
            out.push(format!("{}{}{} = {}{}", a.indent, a.lhs, " ".repeat(pad), a.rhs, cr));
        }
        i = j;
    }
    out.join("\n")
}

fn visit(path: &Path) -> io::Result<()>
{
    if path.is_dir()
    {
        if path.file_name().is_some_and(|n| n == "target")
        {
            return Ok(());
        }
        for entry in fs::read_dir(path)?
        {
            visit(&entry?.path())?;
        }
    }
    else if path.extension().is_some_and(|e| e == "rs")
    {
        let src = fs::read_to_string(path)?;
        let aligned = align(&src);
        if aligned != src
        {
            fs::write(path, aligned)?;
        }
    }
    Ok(())
}

fn main() -> io::Result<()>
{
    for arg in env::args().skip(1)
    {
        visit(Path::new(&arg))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests
{
    use super::align;

    #[test]
    fn aligns_consecutive_statements()
    {
        let src = "    let a = 1;\n    let mut long_name: u32 = 2;\n    self.x = a;\n\n    let b = 3;\n";
        let want = "    let a                  = 1;\n    let mut long_name: u32 = 2;\n    self.x                 = a;\n\n    let b = 3;\n";
        assert_eq!(align(src), want);
        assert_eq!(align(want), want);
    }

    #[test]
    fn ignores_non_assignments()
    {
        let src = "    if a == b\n    x += 1;\n    foo(a = 1);\n    let y =\n    // a = b;\n    Some(x) => y = 2,\n";
        assert_eq!(align(src), src);
    }

    #[test]
    fn aligns_constants_and_breaks_on_indent()
    {
        let src = "pub const A: u8 = 1;\npub(crate) static LONG: u8 = 2;\n    let z = 0;\n";
        let want = "pub const A: u8            = 1;\npub(crate) static LONG: u8 = 2;\n    let z = 0;\n";
        assert_eq!(align(src), want);
    }
}
