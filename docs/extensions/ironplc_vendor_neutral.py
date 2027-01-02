"""
Fails the build when a general page names a vendor.

A reader who uses one product should not have to read about another one, so a
general page describes the concept and links to the vendor's own page. See
"Write for One Environment at a Time" in specs/steering/doc-standards.md.

Links, and sections that only list them, may name a vendor: they are how a
reader gets to that vendor's page. So may the profile that a playground example
runs with, which the reader does not see.

A profile's name, such as ``codesys``, is a value an IronPLC option takes, so it
is allowed anywhere.

There is no list of pages to skip for now: rewrite the text, or move it to the
vendor's page.
"""

import re
from pathlib import Path

from docutils import nodes
from sphinx import addnodes
from sphinx.util import logging

logger = logging.getLogger(__name__)

# What a general page does not name: a vendor or its product, and the file types
# only it uses.
VENDOR_NAMES = re.compile(
    r'TwinCAT|Beckhoff|CODESYS|Beremiz|RuSTy|Open Industry Project'
    r'|\.(?:sln|plcproj|tsproj|tspproj|xti|Tc[A-Z]{3})(?!\w)'
)

# Pages that may name a vendor, because of what they are about. A name ending in
# "/" is a folder. Add a page only when its whole subject is one of these.
VENDOR_PAGES = (
    # One vendor, or one source format.
    'how-to-guides/coming-from/',
    'how-to-guides/integrations/open-industry-project/',
    'reference/base-sets/',
    'reference/compatibility-libraries/',
    'reference/compiler/oip-profile.rst',
    'reference/compiler/problems/P0009.rst',
    'reference/compiler/problems/P6012.rst',
    'reference/compiler/problems/P6013.rst',
    'reference/compiler/problems/P9005.rst',
    'reference/compiler/source-formats/',
    # What sets platforms apart, or what each profile selects.
    'explanation/enabling-dialects-and-features.rst',
    'explanation/ironplc-ecosystem.rst',
    'explanation/why-profiles.rst',
    # Lists of what IronPLC supports, for a reader who looks for their product.
    'how-to-guides/index.rst',
    'index.rst',
    'reference/editor/overview.rst',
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


def source_file(node, doctree, srcdir):
    """The file `node` was written in, relative to `srcdir`, and the line."""
    source, line = _source(node)
    # A docutils include gives a path relative to the working directory.
    path = Path(source or doctree['source']).resolve()
    return path.relative_to(srcdir).as_posix(), line


def find_vendor_names(doctree, srcdir):
    """The first vendor name in each source file of `doctree`, by file."""
    found = {}
    for text in doctree.findall(nodes.Text):
        match = VENDOR_NAMES.search(_visible(text))
        if match is None or isinstance(text.parent, nodes.comment) or _is_link(text):
            continue
        file, line = source_file(text, doctree, srcdir)
        found.setdefault(file, (match.group(), line))
    return found


def is_vendor_page(file):
    return any(
        file.startswith(page) if page.endswith('/') else file == page
        for page in VENDOR_PAGES
    )


def check_vendor_names(app, exception):
    # Runs on every build. Sphinx skips env-check-consistency when no page
    # changed, which would miss a change to this check.
    if exception:
        return

    env = app.env
    srcdir = Path(app.srcdir).resolve()
    found = {}
    for docname in sorted(env.found_docs):
        for file, where in find_vendor_names(env.get_doctree(docname), srcdir).items():
            found.setdefault(file, where)

    for file, (name, line) in sorted(found.items()):
        if is_vendor_page(file):
            continue
        logger.warning(
            f'a general page names "{name}". Describe the concept and link to '
            f'the page for that product. See "Write for One Environment at a '
            f'Time" in specs/steering/doc-standards.md.',
            location=(str(srcdir / file) + (f':{line}' if line else '')),
            type='ironplc', subtype='vendor_name',
        )


def setup(app):
    app.connect('build-finished', check_vendor_names)
    return {
        'version': '0.1',
        'parallel_read_safe': True,
        'parallel_write_safe': True,
    }
