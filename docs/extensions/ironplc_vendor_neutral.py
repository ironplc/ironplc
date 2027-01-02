"""
Fails the build when a general page names a vendor.

A reader who uses one product should not have to read about another one, so a
general page describes the concept and links to the vendor's own page. See
"Write for One Environment at a Time" in specs/steering/doc-standards.md.

Links, and sections that only list them, may name a vendor: they are how a
reader gets to that vendor's page. So may the profile that a playground example
runs with, which the reader does not see.

Files that named a vendor before this check existed are listed in
vendor_neutral_allowlist.txt. Remove a file from it when the file is rewritten.
"""

import re
from pathlib import Path

from docutils import nodes
from sphinx import addnodes
from sphinx.util import logging

logger = logging.getLogger(__name__)

ALLOWLIST_FILENAME = 'vendor_neutral_allowlist.txt'

# What a general page does not name: a vendor or its product, the profile that
# emulates it, and the file types only it uses.
VENDOR_NAMES = re.compile(
    r'TwinCAT|Beckhoff|CODESYS|Beremiz|RuSTy|Open Industry Project'
    r'|(?<![\w-])(?:twincat|codesys|rusty|oip)(?![\w-])'
    r'|\.(?:sln|plcproj|tsproj|tspproj|xti|Tc[A-Z]{3})(?!\w)'
)

# Pages about one vendor, or whose subject is how platforms compare. A name
# ending in "/" is a folder. This is not where a general page goes to be
# exempt: split the page instead.
VENDOR_PAGES = (
    'explanation/ironplc-ecosystem.rst',
    'explanation/why-profiles.rst',
    'how-to-guides/coming-from/',
    'how-to-guides/index.rst',
    'how-to-guides/integrations/open-industry-project/',
    'reference/base-sets/',
    'reference/compatibility-libraries/',
    'reference/compiler/oip-profile.rst',
    'reference/compiler/problems/P0009.rst',
    'reference/compiler/source-formats/twincat.rst',
    'trademarks.rst',
)

LINK_SECTIONS = {'see also', 'references'}


def _names_links(title):
    return title.strip().lower() in LINK_SECTIONS


def _is_link(node):
    """Whether `node` is in a link, or in a section that only lists links."""
    while node is not None:
        if isinstance(node, (nodes.reference, addnodes.pending_xref, addnodes.toctree)):
            return True
        if isinstance(node, nodes.section):
            title = node.next_node(nodes.title)
            if title is not None and _names_links(title.astext()):
                return True
        # A rubric heads what follows it, up to the next one.
        if node.parent is not None and not isinstance(node, nodes.rubric):
            siblings = node.parent.children
            for before in reversed(siblings[:siblings.index(node)]):
                if isinstance(before, nodes.rubric):
                    if _names_links(before.astext()):
                        return True
                    break
        node = node.parent
    return False


def _visible(text):
    """What the reader sees of `text`. Raw HTML, such as the frame a playground
    example runs in, holds its settings in its tags."""
    if isinstance(text.parent, nodes.raw):
        return re.sub(r'<[^>]*>', ' ', text.astext())
    return text.astext()


def _source(node):
    """The file and line `node` was written in, which can be an include."""
    source = line = None
    while node is not None and (source is None or line is None):
        source = source or getattr(node, 'source', None)
        line = line or getattr(node, 'line', None)
        node = node.parent
    return source, line


def _load_allowlist():
    text = (Path(__file__).parent / ALLOWLIST_FILENAME).read_text(encoding='utf-8')
    lines = (line.split('#', 1)[0].strip() for line in text.splitlines())
    return {line for line in lines if line}


def find_vendor_names(doctree, srcdir):
    """The first vendor name in each source file of `doctree`, by file."""
    found = {}
    for text in doctree.findall(nodes.Text):
        match = VENDOR_NAMES.search(_visible(text))
        if match is None or isinstance(text.parent, nodes.comment) or _is_link(text):
            continue
        source, line = _source(text)
        # A docutils include gives a path relative to the working directory.
        path = Path(source or doctree['source']).resolve()
        found.setdefault(path.relative_to(srcdir).as_posix(), (match.group(), line))
    return found


def check_vendor_names(app, exception):
    # Runs on every build. Sphinx skips env-check-consistency when no page
    # changed, which would miss a change to the allowlist.
    if exception:
        return

    env = app.env
    srcdir = Path(app.srcdir).resolve()
    found = {}
    for docname in sorted(env.found_docs):
        for file, where in find_vendor_names(env.get_doctree(docname), srcdir).items():
            found.setdefault(file, where)

    allowlist = _load_allowlist()
    for file, (name, line) in sorted(found.items()):
        if file.startswith(VENDOR_PAGES) or file in allowlist:
            continue
        logger.warning(
            f'a general page names "{name}". Describe the concept and link to '
            f'the page for that product. See "Write for One Environment at a '
            f'Time" in specs/steering/doc-standards.md.',
            location=(str(srcdir / file) + (f':{line}' if line else '')),
            type='ironplc', subtype='vendor_name',
        )
    for file in sorted(allowlist - found.keys()):
        logger.warning(
            f'{file} no longer names a vendor; remove it from {ALLOWLIST_FILENAME}',
            type='ironplc', subtype='vendor_allowlist_stale',
        )


def setup(app):
    app.connect('build-finished', check_vendor_names)
    return {
        'version': '0.1',
        'parallel_read_safe': True,
        'parallel_write_safe': True,
    }
