use sigma_yaml::cipher;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn usage() -> ExitCode
{
    eprint!(
        "usage :\n\
         \x20 yml_crypt encrypt <entree.yml> <sortie.yml> [--key <cle>]\n\
         \x20 yml_crypt decrypt <entree.yml> <sortie.yml> [--key <cle>]\n\
         \x20 yml_crypt pack    <dossier_src> <dossier_dst> [--key <cle>]\n"
    );
    ExitCode::from(2)
}

fn write_file(path: &Path, data: &[u8]) -> bool
{
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty())
    {
        if fs::create_dir_all(parent).is_err()
        {
            return false;
        }
    }
    fs::write(path, data).is_ok()
}

fn encrypt_file(input: &Path, output: &Path) -> bool
{
    let Ok(text) = fs::read(input)
    else
    {
        eprintln!("erreur : lecture de {:?}", input.display().to_string());
        return false;
    };
    if cipher::is_encrypted(&text)
    {
        return write_file(output, &text);
    }
    if let Err(e) = sigma_yaml::parse_bytes(&text)
    {
        eprintln!("{} : {}", input.display(), e);
        return false;
    }
    write_file(output, &cipher::encrypt(&text))
}

fn decrypt_file(input: &Path, output: &Path) -> bool
{
    let Ok(data) = fs::read(input)
    else
    {
        return false;
    };
    if !cipher::is_encrypted(&data)
    {
        return write_file(output, &data);
    }
    match cipher::decrypt(&data)
    {
        Some(plain) => write_file(output, &plain),
        None =>
        {
            eprintln!(
                "erreur : déchiffrement de {:?} (clé invalide ?)",
                input.display().to_string()
            );
            false
        }
    }
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()>
{
    for entry in fs::read_dir(dir)?
    {
        let path = entry?.path();
        let ft = fs::symlink_metadata(&path)?.file_type();
        if ft.is_dir()
        {
            collect_files(&path, out)?;
        }
        else
        {
            out.push(path);
        }
    }
    Ok(())
}

/// Equivalent of `fs::copy_file(..., copy_options::update_existing)`.
fn copy_update_existing(src: &Path, dst: &Path) -> io::Result<()>
{
    if let Ok(dst_meta) = fs::metadata(dst)
    {
        let newer = match (fs::metadata(src)?.modified(), dst_meta.modified())
        {
            (Ok(s), Ok(d)) => s > d,
            _ => true,
        };
        if !newer
        {
            return Ok(());
        }
    }
    fs::copy(src, dst).map(|_| ())
}

fn pack(src: &Path, dst: &Path) -> io::Result<bool>
{
    if !src.is_dir()
    {
        eprintln!(
            "erreur : dossier introuvable {:?}",
            src.display().to_string()
        );
        return Ok(false);
    }
    let mut files = Vec::new();
    collect_files(src, &mut files)?;
    let mut ok = true;
    let mut count = 0;
    for path in files
    {
        if !path.is_file()
        {
            continue;
        }
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if ext == "psd"
        {
            continue;
        }
        let rel = path.strip_prefix(src).unwrap_or(&path);
        let target = dst.join(rel);
        if ext == "yml" || ext == "yaml"
        {
            ok &= encrypt_file(&path, &target);
            count += 1;
        }
        else
        {
            if let Some(parent) = target.parent()
            {
                fs::create_dir_all(parent)?;
            }
            copy_update_existing(&path, &target)?;
        }
    }
    println!(
        "yml_crypt : {} fichier(s) yml chiffré(s) -> {}",
        count,
        dst.display()
    );
    Ok(ok)
}

fn main() -> ExitCode
{
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 4
    {
        return usage();
    }
    let mut i = 4;
    while i + 1 < args.len()
    {
        if args[i] == "--key"
        {
            cipher::set_key(&args[i + 1]);
        }
        i += 2;
    }

    let (a, b) = (Path::new(&args[2]), Path::new(&args[3]));
    let result = match args[1].as_str()
    {
        "encrypt" => Ok(encrypt_file(a, b)),
        "decrypt" => Ok(decrypt_file(a, b)),
        "pack" => pack(a, b),
        _ => return usage(),
    };
    match result
    {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) =>
        {
            eprintln!("erreur : {e}");
            ExitCode::from(1)
        }
    }
}
