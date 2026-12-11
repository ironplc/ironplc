//! Resolving a path that a TwinCAT manifest declares.
//!
//! Every TwinCAT manifest names the next file by a relative,
//! Windows-style path: a `.sln` names its `.tsproj` files, a `.tsproj`
//! names its `.plcproj` files through `PrjFilePath`, and a `.plcproj`
//! names its source files through `<Compile Include>`. All three are
//! resolved the same way, here.

use std::path::{Path, PathBuf};

/// Resolve `declared`, a path as written in a TwinCAT manifest, against
/// `base`, the directory of the manifest that declares it.
///
/// Windows-style `\` separators are normalized to `/` before joining.
pub(super) fn resolve_declared_path(base: &Path, declared: &str) -> PathBuf {
    base.join(declared.replace('\\', "/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_declared_path_when_windows_separators_then_joined_with_forward_slashes() {
        let resolved = resolve_declared_path(
            Path::new("/solutions/MySolution"),
            r"POUs\FUNCTION_BLOCKS\FB_Main.TcPOU",
        );

        assert_eq!(
            resolved,
            PathBuf::from("/solutions/MySolution/POUs/FUNCTION_BLOCKS/FB_Main.TcPOU")
        );
    }
}
