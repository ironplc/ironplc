# Homebrew Formula for installing IronPLC Compiler on macOS or Linux.
#
# This file may be in one of two forms:
# * a template with variables that can be filled in at build time
# * the filled in template
#
# The template form has the following variables:
# * VERSION - the bare version number, such as 1.2.3
# * MACARMSHA256 - the SHA256 of the macOS archive for Apple Silicon
# * MACINTELSHA256 - the SHA256 of the macOS archive for Intel
# * LINUXARMSHA256 - the SHA256 of the Linux archive for ARM64
# * LINUXINTELSHA256 - the SHA256 of the Linux archive for x86_64
#
# `just publish` in the compiler directory fills in the template.
#
# The formula assumes releases are from the GitHub ironplc/ironplc repository
# and that releases are prefixed with "v".
class Ironplc < Formula
    version "${VERSION}"
    desc "IronPLC Compiler"
    homepage "https://www.ironplc.com"
    license "MIT"
  
    # An Apple Silicon Mac runs the Intel binaries only when Rosetta 2 is
    # installed, so each processor gets the archive built for it.
    on_macos do
        on_arm do
            url "https://github.com/ironplc/ironplc/releases/download/v${VERSION}/ironplcc-aarch64-macos.tar.gz"
            sha256 "${MACARMSHA256}"
        end
        on_intel do
            url "https://github.com/ironplc/ironplc/releases/download/v${VERSION}/ironplcc-x86_64-macos.tar.gz"
            sha256 "${MACINTELSHA256}"
        end
    end
    on_linux do
        on_arm do
            url "https://github.com/ironplc/ironplc/releases/download/v${VERSION}/ironplcc-aarch64-linux-musl.tar.gz"
            sha256 "${LINUXARMSHA256}"
        end
        on_intel do
            url "https://github.com/ironplc/ironplc/releases/download/v${VERSION}/ironplcc-x86_64-linux-musl.tar.gz"
            sha256 "${LINUXINTELSHA256}"
        end
    end
  
    def install
      # Keep the binaries and their runtime resources together in libexec, then
      # symlink the executables onto the PATH. The compiler reads its bundled
      # compatibility libraries from <exedir>/resources/libs at runtime, and
      # current_exe() resolves the bin symlink back to libexec -- so the
      # libraries must sit beside the real binaries here, not in bin.
      # The SBOM sits beside the binaries it describes.
      libexec.install "ironplcc", "ironplcvm", "ironplcmcp", "ironplcvmd", "resources", "bom.cdx.json"
      bin.install_symlink libexec/"ironplcc"
      bin.install_symlink libexec/"ironplcvm"
      bin.install_symlink libexec/"ironplcmcp"
      bin.install_symlink libexec/"ironplcvmd"
    end
  end
