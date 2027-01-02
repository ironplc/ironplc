'''
Validates that all --allow-* compiler flags and every Dialect are documented.

This extension reads the source of truth (compiler/parser/src/options.rs),
extracts all allow_* CLI flags and every Dialect::cli_name(), and verifies each
one appears in the relevant doc pages. Each flag is described once, in
includes/allow-flags.rst, which both the explanation page and the ironplcc
reference include.

The flags each dialect enables, and every other list of profiles, dialects or
base sets, are generated rather than checked: see ironplc_profiles.py.

The build fails if any flag or dialect is missing from its doc file(s), ensuring
documentation stays in sync when new flags or dialects are added.
'''
import re
from pathlib import Path
from sys import exit


def _options_text(app):
    """Read the compiler options source of truth (options.rs)."""
    srcdir = Path(app.srcdir)
    options_path = srcdir / '..' / 'compiler' / 'parser' / 'src' / 'options.rs'
    return srcdir, options_path.read_text()


EXPLANATION_DOC = 'explanation/enabling-dialects-and-features.rst'

# The single description of every --allow-* flag, and the pages that show it.
FLAGS_INCLUDE = 'includes/allow-flags.rst'
FLAGS_PAGES = [EXPLANATION_DOC, 'reference/compiler/ironplcc.rst']


def validate_flags(app, config):
    """Check every allow_* field in CompilerOptions has doc entries."""
    srcdir, options_text = _options_text(app)

    # Extract the --allow-* CLI flag string literals declared in the
    # define_compiler_options! macro (e.g. "--allow-c-style-comments").
    #
    # These literals are the FeatureDescriptor.cli_flag values and are the
    # source of truth. An earlier version of this guard matched
    # `pub (allow_\w+): bool` field declarations, but that regex silently
    # stopped matching — and so validated nothing — once the flags moved into
    # the macro (the fields are generated, not written literally). Matching the
    # CLI-flag literals is robust to that macro expansion.
    cli_flags = sorted(set(re.findall(r'"(--allow-[a-z0-9-]+)"', options_text)))
    if not cli_flags:
        print('ironplc_flags: no --allow-* flags found in options.rs; the '
              'source-of-truth format may have changed.')
        exit(1)

    # Each flag's description is written once, as a definition-list entry in
    # FLAGS_INCLUDE, and both pages that list the flags include that file.
    missing = []
    flags_text = (srcdir / FLAGS_INCLUDE).read_text()
    for cli_flag in cli_flags:
        if f'\n``{cli_flag}``\n' not in f'\n{flags_text}':
            missing.append(f'{cli_flag} missing in {FLAGS_INCLUDE}')
    for doc_rel in FLAGS_PAGES:
        if f'.. include:: /{FLAGS_INCLUDE}' not in (srcdir / doc_rel).read_text():
            missing.append(f'{doc_rel} does not include /{FLAGS_INCLUDE}')

    if missing:
        for m in missing:
            print(m)
        exit(1)


def validate_dialects(app, config):
    """Check every Dialect::cli_name() appears on the explanation page.

    The "Supported Dialects" section describes each dialect, so a new one
    cannot ship undocumented (mirrors the --allow-* flag guard above).
    """
    srcdir, options_text = _options_text(app)

    # Extract the dialect cli_name() string literals. Scope the search to the
    # `fn cli_name` body so we do not accidentally pick up display_name() or
    # description() literals. Within that body each arm looks like
    # `Dialect::Variant => "iec61131-3-ed2",`.
    cli_name_match = re.search(
        r'fn cli_name\(.*?\)\s*->\s*&\'static str\s*\{(.*?)\n    \}',
        options_text,
        re.DOTALL,
    )
    if not cli_name_match:
        print('ironplc_flags: could not locate Dialect::cli_name() in '
              'options.rs; the source-of-truth format may have changed.')
        exit(1)

    dialect_names = sorted(set(re.findall(
        r'Dialect::\w+\s*=>\s*"([a-z0-9-]+)"',
        cli_name_match.group(1),
    )))
    if not dialect_names:
        print('ironplc_flags: no dialect cli_names found in options.rs; the '
              'source-of-truth format may have changed.')
        exit(1)

    explanation_text = (srcdir / EXPLANATION_DOC).read_text()
    missing = [
        f'dialect {name} missing in {EXPLANATION_DOC}'
        for name in dialect_names if f'**{name}**' not in explanation_text
    ]

    if missing:
        for m in missing:
            print(m)
        exit(1)


def setup(app):
    app.connect('config-inited', validate_flags)
    app.connect('config-inited', validate_dialects)
    return {
        'version': '0.1',
        'parallel_read_safe': True,
        'parallel_write_safe': True,
    }
