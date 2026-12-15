pub mod lanes;
pub mod library;
pub mod pack;
pub mod runtime;

use std::path::{Path, PathBuf};

/// On Roblox's drive: hard links can't cross volumes.
pub fn root() -> PathBuf {
    std::env::var_os("ROALT_DATA_DIR").map(PathBuf::from).unwrap_or_else(crate::default_dir).join("mods")
}

fn ensure_root() -> std::io::Result<PathBuf> {
    let root = root();
    if !root.is_dir() {
        std::fs::create_dir_all(&root)?;
        crate::restrict_to_user(&root);
    }
    Ok(root)
}

#[cfg(windows)]
pub fn is_ours(path: &Path) -> bool {
    inside(path, &root())
}

fn inside(path: &Path, dir: &Path) -> bool {
    let norm = |p: &Path| {
        let s = p.to_string_lossy().replace('\\', "/");
        if cfg!(windows) || cfg!(target_os = "macos") {
            s.to_lowercase()
        } else {
            s
        }
    };
    let (p, d) = (norm(path), norm(dir));
    let d = d.trim_end_matches('/');
    p == d || p.strip_prefix(d).is_some_and(|rest| rest.starts_with('/'))
}

#[cfg(test)]
mod tests {
    #[test]
    fn inside() {
        use std::path::Path;
        let d = Path::new(r"C:\Users\a\AppData\Local\RoALT\mods");
        if cfg!(windows) || cfg!(target_os = "macos") {
            assert!(super::inside(Path::new(r"c:\users\A\appdata\local\roalt\MODS\runtime\x\RobloxPlayerBeta.exe"), d));
        } else {
            assert!(super::inside(Path::new(r"C:\Users\a\AppData\Local\RoALT\mods\runtime\x\RobloxPlayerBeta.exe"), d));
            assert!(!super::inside(Path::new(r"c:\users\A\appdata\local\roalt\MODS\runtime\x\RobloxPlayerBeta.exe"), d));
        }
        assert!(!super::inside(Path::new(r"C:\Users\a\AppData\Local\RoALT\mods-old\x.exe"), d));
        assert!(!super::inside(Path::new(r"C:\Users\a\AppData\Local\Roblox\Versions\v\RobloxPlayerBeta.exe"), d));
    }
}
