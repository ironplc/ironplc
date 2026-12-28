//! File type detection and classification

use std::path::Path;

/// The manifests that name a TwinCAT project: the two files a user
/// actually opens.
///
/// `.tsproj` and `.tspproj` are deliberately absent. Each is part of the resolution chain --
/// a `.sln` reaches its `.plcproj` files through one -- but it is not an
/// entry point, because nobody opens a solution by naming its system
/// project.
pub(crate) const TWINCAT_MANIFESTS: &[&str] = &["sln", "plcproj"];

/// How a file of one [`FileType`] may be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Support {
    /// Read when named directly, or when found by enumerating a folder.
    Direct,
    /// Read only when a project manifest names it, such as a TwinCAT
    /// `.plcproj`'s `<Compile Include>`; never on its own. Holds the
    /// extensions of the manifests a user names to read the file: the
    /// project's entry points.
    ThroughManifest(&'static [&'static str]),
    /// Not read at all.
    Unsupported,
}

/// Represents the type of source file
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileType {
    /// Structured Text files (.st, .iec)
    StructuredText,
    /// XML files (.xml)
    Xml,
    /// TwinCAT files (.TcPOU, .TcGVL, .TcDUT, .TcIO, .TcTTO)
    TwinCat,
    /// Unknown file type
    Unknown,
}

impl FileType {
    /// Determines the file type based on the file extension
    pub fn from_path(path: &Path) -> Self {
        match path.extension().and_then(|ext| ext.to_str()) {
            Some(ext) if ext.eq_ignore_ascii_case("xml") => FileType::Xml,
            Some(ext) if ext.eq_ignore_ascii_case("st") => FileType::StructuredText,
            Some(ext) if ext.eq_ignore_ascii_case("iec") => FileType::StructuredText,
            Some(ext) if ext.eq_ignore_ascii_case("tcpou") => FileType::TwinCat,
            Some(ext) if ext.eq_ignore_ascii_case("tcgvl") => FileType::TwinCat,
            Some(ext) if ext.eq_ignore_ascii_case("tcdut") => FileType::TwinCat,
            // .TcIO holds Beckhoff TwinCAT INTERFACE declarations — a
            // separate object type from POU/GVL/DUT, stored in its own
            // extension. See specs/design/beckhoff-twincat-dialect.md §1.3.
            Some(ext) if ext.eq_ignore_ascii_case("tcio") => FileType::TwinCat,
            // .TcTTO holds one task: its cycle time, priority and the
            // programs it calls. See specs/design/twincat-task-files.md.
            Some(ext) if ext.eq_ignore_ascii_case("tctto") => FileType::TwinCat,
            _ => FileType::Unknown,
        }
    }

    /// Returns how a file of this type may be read.
    pub fn support(&self) -> Support {
        match self {
            FileType::StructuredText | FileType::Xml => Support::Direct,
            // TwinCAT builds a file only because a `.plcproj` names it
            // (ADR-0071).
            FileType::TwinCat => Support::ThroughManifest(TWINCAT_MANIFESTS),
            FileType::Unknown => Support::Unsupported,
        }
    }

    /// Determines the file type based on content inspection.
    ///
    /// This is useful when no file extension is available (e.g., playground input).
    /// Valid Structured Text never starts with `<`, so this is a reliable heuristic.
    pub fn from_content(content: &str) -> Self {
        let trimmed = content.trim_start();
        if trimmed.starts_with('<') {
            if trimmed.contains("TcPlcObject") {
                FileType::TwinCat
            } else {
                FileType::Xml
            }
        } else {
            FileType::StructuredText
        }
    }

    /// Returns the file extensions associated with this file type
    pub fn extensions(&self) -> &'static [&'static str] {
        match self {
            FileType::StructuredText => &["st", "iec"],
            FileType::Xml => &["xml"],
            FileType::TwinCat => &["TcPOU", "TcGVL", "TcDUT", "TcIO", "TcTTO"],
            FileType::Unknown => &[],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use spec_test_macro::spec_test;
    use std::path::PathBuf;

    #[test]
    fn file_type_from_path_st() {
        let path = PathBuf::from("test.st");
        assert_eq!(FileType::from_path(&path), FileType::StructuredText);
    }

    #[test]
    fn file_type_from_path_iec() {
        let path = PathBuf::from("test.iec");
        assert_eq!(FileType::from_path(&path), FileType::StructuredText);
    }

    #[test]
    fn file_type_from_path_xml() {
        let path = PathBuf::from("test.xml");
        assert_eq!(FileType::from_path(&path), FileType::Xml);
    }

    #[test]
    fn file_type_from_path_unknown() {
        let path = PathBuf::from("test.txt");
        assert_eq!(FileType::from_path(&path), FileType::Unknown);
    }

    #[spec_test(REQ_TTF_sources_001)]
    fn file_type_from_path_when_tctto_in_any_case_then_twincat_read_through_manifest() {
        for name in ["PlcTask.TcTTO", "PlcTask.tctto", "PlcTask.TCTTO"] {
            let file_type = FileType::from_path(&PathBuf::from(name));
            assert_eq!(file_type, FileType::TwinCat);
            assert_eq!(
                file_type.support(),
                Support::ThroughManifest(TWINCAT_MANIFESTS)
            );
        }
    }

    #[test]
    fn file_type_from_path_tcpou() {
        let path = PathBuf::from("MAIN.TcPOU");
        assert_eq!(FileType::from_path(&path), FileType::TwinCat);
    }

    #[test]
    fn file_type_from_path_tcgvl() {
        let path = PathBuf::from("GVL_Main.TcGVL");
        assert_eq!(FileType::from_path(&path), FileType::TwinCat);
    }

    #[test]
    fn file_type_from_path_tcdut() {
        let path = PathBuf::from("ST_MyStruct.TcDUT");
        assert_eq!(FileType::from_path(&path), FileType::TwinCat);
    }

    #[test]
    fn file_type_from_path_tcio() {
        let path = PathBuf::from("I_Drivable.TcIO");
        assert_eq!(FileType::from_path(&path), FileType::TwinCat);
    }

    #[test]
    fn file_type_case_insensitive() {
        let path = PathBuf::from("test.XML");
        assert_eq!(FileType::from_path(&path), FileType::Xml);

        let path = PathBuf::from("test.ST");
        assert_eq!(FileType::from_path(&path), FileType::StructuredText);

        let path = PathBuf::from("main.tcpou");
        assert_eq!(FileType::from_path(&path), FileType::TwinCat);
    }

    #[test]
    fn support_when_each_file_type_then_how_it_is_read() {
        assert_eq!(FileType::StructuredText.support(), Support::Direct);
        assert_eq!(FileType::Xml.support(), Support::Direct);
        assert_eq!(
            FileType::TwinCat.support(),
            Support::ThroughManifest(&["sln", "plcproj"])
        );
        assert_eq!(FileType::Unknown.support(), Support::Unsupported);
    }

    #[test]
    fn from_content_when_plcopen_xml_then_returns_xml() {
        let content = r#"<?xml version="1.0" encoding="utf-8"?>
<project xmlns="http://www.plcopen.org/xml/tc6_0201">
</project>"#;
        assert_eq!(FileType::from_content(content), FileType::Xml);
    }

    #[test]
    fn from_content_when_twincat_xml_then_returns_twincat() {
        let content = r#"<?xml version="1.0" encoding="utf-8"?>
<TcPlcObject Version="1.1.0.1">
  <POU Name="MAIN" Id="{00000000-0000-0000-0000-000000000000}" SpecialFunc="None">
  </POU>
</TcPlcObject>"#;
        assert_eq!(FileType::from_content(content), FileType::TwinCat);
    }

    #[test]
    fn from_content_when_twincat_interface_xml_then_returns_twincat() {
        let content = r#"<?xml version="1.0" encoding="utf-8"?>
<TcPlcObject Version="1.1.0.1">
  <Itf Name="I_Drivable" Id="{00000000-0000-0000-0000-000000000000}">
    <Declaration><![CDATA[INTERFACE I_Drivable]]></Declaration>
  </Itf>
</TcPlcObject>"#;
        assert_eq!(FileType::from_content(content), FileType::TwinCat);
    }

    #[test]
    fn from_content_when_structured_text_then_returns_st() {
        let content = "PROGRAM Main\nEND_PROGRAM";
        assert_eq!(FileType::from_content(content), FileType::StructuredText);
    }

    #[test]
    fn from_content_when_leading_whitespace_xml_then_returns_xml() {
        let content = "  \n  <?xml version=\"1.0\"?>\n<project xmlns=\"http://www.plcopen.org/xml/tc6_0201\"/>";
        assert_eq!(FileType::from_content(content), FileType::Xml);
    }

    #[test]
    fn file_type_extensions() {
        assert_eq!(FileType::StructuredText.extensions(), &["st", "iec"]);
        assert_eq!(FileType::Xml.extensions(), &["xml"]);
        assert_eq!(
            FileType::TwinCat.extensions(),
            &["TcPOU", "TcGVL", "TcDUT", "TcIO", "TcTTO"]
        );
        let empty: &[&str] = &[];
        assert_eq!(FileType::Unknown.extensions(), empty);
    }
}
