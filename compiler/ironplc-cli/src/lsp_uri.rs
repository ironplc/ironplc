//! Converts between the file URIs of the language server protocol and the
//! file paths the compiler uses.
//!
//! One file can be spelled as many URIs: `file:///c%3A/a.st`,
//! `file:///c:/a.st` and `file:///C:/a.st` all name `C:\a.st`. The language
//! server looks files up and publishes diagnostics by URI, so everything here
//! goes through the one spelling that `file_uri` builds.
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use ironplc_dsl::core::FileId;
use lsp_types::Uri;
use percent_encoding::{percent_decode_str, utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};

/// The ASCII characters encoded in a segment of a URI path: all but the
/// "unreserved" characters of RFC 3986. A URI may hold more characters than
/// that as they are (such as `:`), but VS Code encodes them too, and matching
/// it means the server sends the URI that VS Code sent.
const ENCODED: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// `ENCODED` for a whole path, which keeps the `/` between segments.
const ENCODED_PATH: &AsciiSet = &ENCODED.remove(b'/');

/// Converts a `file://` URI to the file system path it names.
///
/// The URI path is percent-decoded (editors send `c%3A` for `c:`), and a host
/// becomes the server of a UNC path. On Windows the `/` that a URI puts before
/// the drive letter is removed and the separators become native, so that
/// `file:///C:/a/b.st` names `C:\a\b.st` and matches the paths found by
/// reading the directory.
pub(crate) fn to_path_buf(uri: &Uri) -> Result<PathBuf, ()> {
    let path = decode(uri.path().as_str())?;
    let host = match uri.authority() {
        Some(authority) => decode(authority.host().as_str())?,
        None => Cow::Borrowed(""),
    };
    let path = if host.is_empty() || host.eq_ignore_ascii_case("localhost") {
        path
    } else {
        Cow::Owned(format!("//{host}{path}"))
    };

    if cfg!(windows) {
        let path = strip_slash_before_drive(&path).replace('/', "\\");
        Ok(Path::new(&path).components().collect())
    } else {
        Ok(PathBuf::from(path.as_ref()))
    }
}

/// Percent-decodes `text`, which must then be UTF-8.
fn decode(text: &str) -> Result<Cow<'_, str>, ()> {
    percent_decode_str(text).decode_utf8().map_err(|_| ())
}

/// Returns true if `path` starts with a drive letter, as in `C:/a`.
fn starts_with_drive(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// Removes the leading `/` of a URI path that starts with a drive letter
/// (`/C:/a` becomes `C:/a`) and returns any other path unchanged.
fn strip_slash_before_drive(path: &str) -> &str {
    match path.strip_prefix('/') {
        Some(rest) if starts_with_drive(rest) => rest,
        _ => path,
    }
}

/// Builds the `file://` URI that names `path`.
///
/// This does not use the rules of the host's file system, except to decide
/// whether `\` separates the parts of a path that has neither a drive letter
/// nor a UNC server: it is an ordinary character in a Unix file name.
fn file_uri(path: &str) -> String {
    let path = if cfg!(windows) || starts_with_drive(path) || path.starts_with(r"\\") {
        Cow::Owned(path.replace('\\', "/"))
    } else {
        Cow::Borrowed(path)
    };

    // `//server/share/a.st` is a UNC path, whose server is the URI's host.
    let (host, path) = match path.strip_prefix("//") {
        Some(rest) => rest.split_at(rest.find('/').unwrap_or(rest.len())),
        None => ("", path.as_ref()),
    };
    let host = host.to_ascii_lowercase();

    let mut path = path.strip_prefix('/').unwrap_or(path).to_string();
    if starts_with_drive(&path) {
        // Drive letters ignore case. VS Code sends them in lower case.
        path[..1].make_ascii_lowercase();
    }

    format!(
        "file://{}/{}",
        utf8_percent_encode(&host, ENCODED),
        utf8_percent_encode(&path, ENCODED_PATH)
    )
}

/// A hashable, equality-comparable key derived from an LSP `Uri`.
///
/// A file has one key, however the client spelled its URI and whether the key
/// comes from that URI or from the compiler's `FileId`.
///
/// `lsp_types::Uri` wraps `fluent_uri::Uri`, which contains interior
/// `Cell`s for caching parse results. Although the `Hash` and `Eq`
/// impls today only read the immutable string content, using such a
/// type as a `HashMap`/`HashSet` key is brittle: a future change in
/// the upstream crate could silently break lookups. Convert to this
/// newtype at the boundary so the collections store nothing more
/// than the canonical URI string.
#[derive(Clone, Debug, Hash, Eq, PartialEq)]
pub(crate) struct UriKey(String);

impl UriKey {
    /// Build a `UriKey` from a URI that the client sent.
    ///
    /// A URI that does not name a file, such as `untitled:Untitled-1`, has no
    /// other spelling to agree with and is kept as it is.
    pub(crate) fn from_uri(uri: &Uri) -> Self {
        uri.scheme()
            .filter(|scheme| scheme.eq_lowercase("file"))
            .and_then(|_| to_path_buf(uri).ok())
            .and_then(|path| Self::from_file_id(&FileId::from_path(&path)))
            .unwrap_or_else(|| Self(uri.as_str().to_string()))
    }

    /// Build a `UriKey` from a compiler `FileId`.
    ///
    /// Returns `None` only when there is no file: for `FileId::BuiltIn`, for
    /// `FileId::File` with an empty path (which the analyzer uses as a
    /// placeholder for whole-project diagnostics like "no source files"), and
    /// for a node the compiler synthesized.
    pub(crate) fn from_file_id(file_id: &FileId) -> Option<Self> {
        match file_id {
            FileId::File(path) if !path.is_empty() && !file_id.is_synthesized() => {
                Some(Self(file_uri(path)))
            }
            FileId::File(_) | FileId::BuiltIn => None,
        }
    }

    /// Reconstruct an LSP `Uri` from this key for outbound LSP
    /// notifications. The key only ever holds the string of a `Uri` or one
    /// that `file_uri` encoded, so parsing must succeed.
    pub(crate) fn to_uri(&self) -> Uri {
        Uri::from_str(&self.0).expect("UriKey holds a valid Uri")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    fn key_of_uri(uri: &str) -> UriKey {
        UriKey::from_uri(&Uri::from_str(uri).unwrap())
    }

    #[test]
    fn strip_slash_before_drive_when_drive_letter_then_removes_slash() {
        assert_eq!(strip_slash_before_drive("/C:/Users/a"), "C:/Users/a");
    }

    #[test]
    fn strip_slash_before_drive_when_unix_path_then_unchanged() {
        assert_eq!(strip_slash_before_drive("/home/a"), "/home/a");
    }

    #[test]
    fn to_path_buf_when_percent_encoded_then_decodes() {
        let uri = Uri::from_str("file:///home/my%20dir/a.st").unwrap();
        let path = to_path_buf(&uri).unwrap();
        assert!(path.ends_with("my dir/a.st"), "{path:?}");
    }

    #[test]
    fn to_path_buf_when_host_then_path_keeps_server() {
        let uri = Uri::from_str("file://server/share/a.st").unwrap();
        assert_eq!(
            to_path_buf(&uri).unwrap(),
            PathBuf::from("//server/share/a.st")
        );
    }

    #[test]
    fn to_path_buf_when_not_utf8_then_error() {
        assert!(to_path_buf(&Uri::from_str("file:///a%FF.st").unwrap()).is_err());
    }

    /// The expected URIs are the ones VS Code's `Uri.file(path).toString()`
    /// gives.
    #[rstest]
    #[case::unix("/home/me/a.st", "file:///home/me/a.st")]
    #[case::drive_upper(r"C:\plc\a.st", "file:///c%3A/plc/a.st")]
    #[case::drive_lower(r"c:\plc\a.st", "file:///c%3A/plc/a.st")]
    #[case::drive_mixed_separators(r"C:\plc/a.st", "file:///c%3A/plc/a.st")]
    #[case::folder_named_as_drive("/home/c:/a.st", "file:///home/c%3A/a.st")]
    #[case::space("/my plc/a.st", "file:///my%20plc/a.st")]
    #[case::percent("/100%25/a.st", "file:///100%2525/a.st")]
    #[case::hash("/a#b/a.st", "file:///a%23b/a.st")]
    #[case::question("/a?b/a.st", "file:///a%3Fb/a.st")]
    #[case::non_ascii("/Tür/a.st", "file:///T%C3%BCr/a.st")]
    #[case::unreserved("/a-b_c.d~e/(1)+a.st", "file:///a-b_c.d~e/%281%29%2Ba.st")]
    #[case::unc(r"\\Server\My Share\a.st", "file://server/My%20Share/a.st")]
    #[case::unc_wsl(r"\\wsl$\Ubuntu\a.st", "file://wsl%24/Ubuntu/a.st")]
    fn to_uri_when_key_from_file_id_then_encoded_as_vs_code_does(
        #[case] path: &str,
        #[case] expected: &str,
    ) {
        let key = UriKey::from_file_id(&FileId::from_string(path)).unwrap();
        assert_eq!(key.to_uri().as_str(), expected);
    }

    #[rstest]
    #[case::drive_encoded("file:///c%3A/plc/a.st", r"C:\plc\a.st")]
    #[case::drive_encoded_lower_hex("file:///c%3a/plc/a.st", r"c:\plc\a.st")]
    #[case::drive_lower("file:///c:/plc/a.st", r"C:\plc\a.st")]
    #[case::drive_upper("file:///C:/plc/a.st", r"c:\plc\a.st")]
    #[case::space("file:///my%20plc/a.st", "/my plc/a.st")]
    #[case::percent("file:///100%2525/a.st", "/100%25/a.st")]
    #[case::hash("file:///a%23b/a.st", "/a#b/a.st")]
    #[case::question("file:///a%3Fb/a.st", "/a?b/a.st")]
    #[case::non_ascii("file:///T%C3%BCr/a.st", "/Tür/a.st")]
    #[case::characters_left_as_they_are("file:///(1)+a.st", "/(1)+a.st")]
    #[case::localhost("file://localhost/plc/a.st", "/plc/a.st")]
    #[case::unc("file://server/My%20Share/a.st", r"\\server\My Share\a.st")]
    #[case::unc_case("file://SERVER/share/a.st", r"\\Server\share\a.st")]
    fn from_uri_when_names_file_then_equals_key_from_file_id(
        #[case] uri: &str,
        #[case] path: &str,
    ) {
        let from_file_id = UriKey::from_file_id(&FileId::from_string(path)).unwrap();
        assert_eq!(key_of_uri(uri), from_file_id);
    }

    /// `\` separates folders on Windows only.
    #[cfg(not(windows))]
    #[test]
    fn from_uri_when_unix_file_name_has_backslash_then_kept_in_name() {
        let key = key_of_uri("file:///plc/a%5Cb.st");
        assert_eq!(key.to_uri().as_str(), "file:///plc/a%5Cb.st");
    }

    #[rstest]
    #[case::other_scheme("untitled:Untitled-1")]
    #[case::not_utf8("file:///a%FF.st")]
    fn from_uri_when_names_no_path_then_kept_as_sent(#[case] uri: &str) {
        assert_eq!(key_of_uri(uri).to_uri().as_str(), uri);
    }

    #[rstest]
    #[case::builtin(FileId::builtin())]
    #[case::whole_project(FileId::default())]
    #[case::synthesized(ironplc_dsl::core::SourceSpan::synthesized().file_id)]
    fn from_file_id_when_no_file_then_none(#[case] file_id: FileId) {
        assert!(UriKey::from_file_id(&file_id).is_none());
    }
}
