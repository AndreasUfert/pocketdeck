//! Host CLI to exercise login and sync without the device.
//!
//! Usage: readeck-cli <login|list|sync> [--base URL] [--state DIR] [--dir DIR]
//! The token is kept in <state>/token (mode 0600, never commit it).

use anyhow::{bail, Context, Result};
use pocketdeck::{agent, auth, readeck::Client, store, sync};
use std::path::PathBuf;

struct Args {
    cmd: String,
    base: String,
    state: PathBuf,
    dir: PathBuf,
}

fn parse_args() -> Result<Args> {
    let mut it = std::env::args().skip(1);
    let cmd = it.next().unwrap_or_default();
    let mut a = Args {
        cmd,
        // No built-in server: --base or READECK_URL.
        base: std::env::var("READECK_URL").unwrap_or_default(),
        state: ".state".into(),
        dir: "out/articles".into(),
    };
    while let Some(flag) = it.next() {
        let val = it.next().with_context(|| format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--base" => a.base = val,
            "--state" => a.state = val.into(),
            "--dir" => a.dir = val.into(),
            _ => bail!("unknown option {flag}"),
        }
    }
    if a.base.is_empty() && matches!(a.cmd.as_str(), "login" | "list" | "sync") {
        bail!("no server: use --base URL or set READECK_URL");
    }
    Ok(a)
}

fn load_token(a: &Args) -> Result<String> {
    store::load_token(&a.state)?
        .with_context(|| format!("no token in {}, run `login` first", store::token_path(&a.state).display()))
}

fn main() -> Result<()> {
    let a = parse_args()?;
    let agent = agent();
    match a.cmd.as_str() {
        "login" => {
            let token = auth::device_login(&agent, &a.base, |p| {
                println!("Open:    {}", p.verification_uri_complete);
                println!("or:      {}  and enter code {}", p.verification_uri, p.user_code);
                println!("Valid for {} s. Waiting for approval ...", p.expires_in);
            })?;
            store::save_token(&a.state, &token)?;
            println!("Logged in, token saved to {}", store::token_path(&a.state).display());
        }
        "list" => {
            let client = Client::new(agent, &a.base, &load_token(&a)?);
            let items = client.unread_articles()?;
            for b in &items {
                println!(
                    "{}  {}  {:>3}%  {}  ({})",
                    b.id,
                    &b.created[..10.min(b.created.len())],
                    b.read_progress,
                    b.title,
                    b.site_name
                );
            }
            println!("{} unread articles", items.len());
        }
        "sync" => {
            let client = Client::new(agent, &a.base, &load_token(&a)?);
            let r = sync::pull_new(&client, &a.dir, |i, n, title| {
                println!("[{}/{}] {}", i + 1, n, title);
            })?;
            println!(
                "downloaded {}, already present {}, failed {}",
                r.downloaded.len(),
                r.already_present,
                r.failed.len()
            );
            for (b, e) in &r.failed {
                println!("  failed {} ({}): {}", b.id, b.title, e);
            }
        }
        // Reads a copy of the device's books.db: progress <books.db> [device dir]
        "progress" => {
            let p = pocketdeck::progress::read_progress(
                std::path::Path::new(&a.base),
                &a.dir.to_string_lossy(),
                &a.state.join("books-copy"),
            )?;
            for (id, v) in p {
                println!("{id}  {:.0}%", v * 100.0);
            }
        }
        // Decodes a thumbnail like the device app: thumb <file.jpg>
        "thumb" => {
            let g = pocketdeck::thumb::load_gray(std::path::Path::new(&a.base), 220, 124)?;
            let avg = g.pixels.iter().map(|&p| p as u64).sum::<u64>() / g.pixels.len() as u64;
            println!("{} x {}, mean gray {avg}", g.width, g.height);
        }
        // Lists a copy of the reader cache: cache <dir>
        "cache" => {
            use pocketdeck::readercache;
            let dir = std::path::Path::new(&a.base);
            if let Some(e) = readercache::newest_since(dir, std::time::UNIX_EPOCH) {
                println!("newest: {} page {} of {} -> {:.0}%", e.hash, e.page, e.pages, e.progress() * 100.0);
            }
            for d in std::fs::read_dir(dir)?.flatten() {
                let h = d.file_name().to_string_lossy().into_owned();
                if let Some(e) = readercache::read_entry(dir, &h) {
                    println!("{h} page {} of {} -> {:.0}%", e.page, e.pages, e.progress() * 100.0);
                }
            }
        }
        // Shows what the app would write into a copy of view.json: desktop <view.json>
        "desktop" => {
            let text = std::fs::read_to_string(&a.base)?;
            match pocketdeck::desktop::register(&text, "pocketdeck", "Pocketdeck")? {
                Some(t) => print!("{t}"),
                None => println!("unchanged"),
            }
        }
        _ => bail!("usage: readeck-cli <login|list|sync|progress|thumb|cache|desktop> [--base URL] [--state DIR] [--dir DIR]"),
    }
    Ok(())
}
