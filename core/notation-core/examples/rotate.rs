//! Offline rotation. See docs/file-format.md for the input and recovery procedure.
use notation_core::vault;
use std::io::{self, BufRead, IsTerminal};
use std::path::PathBuf;
use zeroize::Zeroizing;

fn main() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let output = args.next().ok_or_else(|| io::Error::other("expected output directory"))?;
    let sources: Vec<_> = args.collect();
    if sources.is_empty() || io::stdin().is_terminal() {
        return Err(io::Error::other("supply input packages and pipe the two passwords on stdin"));
    }
    let mut input = io::stdin().lock();
    let mut password = || -> io::Result<_> {
        let mut line = Zeroizing::new(String::new());
        input.read_line(&mut line)?;
        while line.ends_with(['\r', '\n']) { line.pop(); }
        if line.is_empty() { return Err(io::Error::other("missing password")); }
        Ok(line)
    };
    let old = password()?;
    let new = password()?;
    if old == new || new.chars().count() < 8 {
        return Err(io::Error::other("choose a different password of at least eight characters"));
    }
    for source in &sources {
        vault::unlock(source, &old)?;
    }
    let target = vault::create(&new)?;
    std::fs::create_dir(&output)?;
    for source in sources {
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes).map_err(io::Error::other)?;
        let id = format!("{:032x}", u128::from_be_bytes(bytes));
        let copy = output.join(format!("{id}.notation"));
        vault::rekey(&source, &copy, &id, &target)?;
        println!("{} -> {}", source.display(), copy.display());
    }
    vault::lock_all();
    Ok(())
}
