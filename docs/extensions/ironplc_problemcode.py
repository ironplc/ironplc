'''
Defines a directive that formats problem codes and automatically generates the problem index.
'''
import csv
import re
from pathlib import Path, PurePosixPath
from urllib.parse import quote
from sphinx import addnodes
from sphinx.locale import _
from docutils import nodes
from docutils.parsers.rst import Directive
from sys import exit
from os import listdir
from os.path import join

# Check that for each problem code that the compiler can emit that we have a file
# for that code and create a variable with the message text.
compiler_help_topics = set([v.split('.')[0] for v in listdir(join('reference', 'compiler', 'problems'))])
extension_help_topics = set([v.split('.')[0] for v in listdir(join('reference', 'editor', 'problems'))])
runtime_help_topics = set([v.split('.')[0] for v in listdir(join('reference', 'runtime', 'problems'))])
help_topics = compiler_help_topics.union(extension_help_topics).union(runtime_help_topics)
problem_infos = dict()

class ProblemCode:
    def __init__(self, message):
        self.message = message

definitions = [
    join('..', 'compiler', 'problems', 'resources', 'problem-codes.csv'),
    join('..', 'integrations', 'vscode', 'resources', 'problem-codes.csv'),
    join('..', 'compiler', 'vm', 'resources', 'problem-codes.csv'),
    join('..', 'compiler', 'vm-cli', 'resources', 'problem-codes.csv'),
]

for definition in definitions:
    with open(definition) as fp:
        problem_codes = csv.reader(fp)
        # Skip the header
        next(problem_codes)

        for row in problem_codes:
            code = row[0]
            if code not in help_topics:
                print('Missing help topic for ' + code)
                exit(1)
            problem_infos[code] = ProblemCode(row[2])

class ProblemSummary(Directive):
    required_arguments = 1
    def run(self):
        code = self.arguments[0]
        message = problem_infos[code].message

        items = [
            ProblemSummary.make_item('Code', code),
            ProblemSummary.make_item('Message', message),
        ]
        
        return [nodes.definition_list('', *items)]
    
    @staticmethod
    def make_item(key, value):
        return nodes.definition_list_item(
            '',
            nodes.term('', '', nodes.strong(text=key)),
            nodes.definition('', nodes.paragraph(text=value))
            )

class ProblemIndex(Directive):
    """Emit a ``toctree`` of every problem-code page in the current directory.

    Usage (in a problems ``index.rst``)::

        .. problem-index:: V

    The single argument is the code prefix (``P``, ``E`` or ``V``). The list of
    pages is computed at parse time from the sibling ``<prefix>####.rst`` files
    and sorted by numeric code, so the committed source stays a stable stub and
    never produces merge conflicts when problem codes are added.
    """
    required_arguments = 1
    optional_arguments = 0
    has_content = False

    def run(self):
        env = self.state.document.settings.env
        prefix = self.arguments[0]

        docdir = PurePosixPath(env.docname).parent
        srcdir = Path(env.doc2path(env.docname)).parent

        pattern = re.compile(rf'{re.escape(prefix)}\d+$')
        stems = [
            path.stem
            for path in srcdir.glob(f'{prefix}*.rst')
            if pattern.match(path.stem)
        ]
        stems.sort(key=lambda stem: int(re.match(rf'{re.escape(prefix)}(\d+)', stem).group(1)))

        docnames = [str(docdir / stem) for stem in stems]

        subnode = addnodes.toctree()
        subnode['parent'] = env.docname
        subnode['entries'] = [(None, docname) for docname in docnames]
        subnode['includefiles'] = docnames
        subnode['maxdepth'] = 1
        subnode['caption'] = None
        subnode['glob'] = False
        subnode['hidden'] = False
        subnode['includehidden'] = False
        subnode['numbered'] = 0
        subnode['titlesonly'] = False
        subnode.source, subnode.line = self.state_machine.get_source_and_line(self.lineno)

        wrappernode = nodes.compound(classes=['toctree-wrapper'])
        wrappernode.append(subnode)
        return [wrappernode]

_PROBLEM_PAGE_RE = re.compile(r'^reference/(compiler|editor|runtime)/problems/([PEV]\d+)$')


def _problem_code_for_docname(docname):
    """Return the problem code (e.g. 'P0001') if docname is a problem page, else None."""
    match = _PROBLEM_PAGE_RE.match(PurePosixPath(docname).as_posix())
    if not match:
        return None
    return match.group(2)


def append_problem_feedback(app, docname, source):
    """Append a 'Think IronPLC is wrong?' admonition to every problem-code page."""
    code = _problem_code_for_docname(docname)
    if code is None:
        return

    params = (
        f"template={quote('compatibility_gap.md', safe='')}"
        f"&title={quote(f'Diagnostic {code} appears incorrect', safe='')}"
        f"&labels={quote('problem-code-feedback', safe='')}"
    )
    url = f"https://github.com/ironplc/ironplc/issues/new?{params}"

    feedback_rst = (
        "\n\n.. admonition:: Think IronPLC is wrong about this?\n"
        "   :class: tip\n\n"
        f"   If you believe this diagnostic is incorrect, `open an issue on GitHub <{url}>`__\n"
        "   with a small sample that demonstrates the problem.\n"
    )
    source[0] = source[0] + feedback_rst


def check_problem_page_title(app, doctree):
    """Fail the build when a problem-code page is titled with another code.

    A new page usually starts as a copy of an existing one. A title left over
    from the original sends the reader to the wrong code, and nothing else on
    the page reveals it.
    """
    code = _problem_code_for_docname(app.env.docname)
    if code is None:
        return

    title = next(doctree.findall(nodes.title), None)
    text = title.astext() if title is not None else None
    if text != code:
        from sphinx.util import logging
        logging.getLogger(__name__).warning(
            f"{app.env.docname}: page title is {text!r} but the page documents {code}",
            type='ironplc', subtype='problem_page_title',
        )


REDIRECT_TEMPLATE = """\
<!DOCTYPE html>
<html>
<head>
  <meta charset="utf-8">
  <title>Redirecting\u2026</title>
  <link rel="canonical" href="/{new_path}">
  <meta http-equiv="refresh" content="0; url=/{new_path}">
  <script>window.location.replace('/{new_path}' + window.location.search);</script>
</head>
<body>
  <p>This page has moved to <a href="/{new_path}">/{new_path}</a>.</p>
</body>
</html>
"""

# Old path prefix -> new path prefix (relative to build output root)
PROBLEM_REDIRECTS = [
    ('compiler/problems', 'reference/compiler/problems'),
    ('vscode/problems',   'reference/editor/problems'),
    ('runtime/problems',  'reference/runtime/problems'),
]

def generate_redirects(app, exception):
    """Generate redirect HTML pages at old URLs after a successful build."""
    if exception:
        return

    from sphinx.util import logging
    logger = logging.getLogger(__name__)

    outdir = Path(app.outdir)

    for old_prefix, new_prefix in PROBLEM_REDIRECTS:
        new_dir = outdir / new_prefix
        if not new_dir.exists():
            logger.warning(f"Expected output directory not found: {new_dir}")
            continue

        old_dir = outdir / old_prefix
        old_dir.mkdir(parents=True, exist_ok=True)

        for html_file in new_dir.glob('*.html'):
            new_path = f"{new_prefix}/{html_file.name}"
            redirect_file = old_dir / html_file.name
            redirect_file.write_text(
                REDIRECT_TEMPLATE.format(new_path=new_path),
                encoding='utf-8',
            )

        logger.info(f"Generated redirects: {old_prefix}/ -> {new_prefix}/")

# Minimum length, in characters, of the rendered <article> text on a problem-code
# page. Pages below this threshold get clustered as near-duplicates by search
# engines (Google reported P4008 as "Duplicate without user-selected canonical"
# for this reason). Calibrated against the page that triggered the incident
# (~600 chars) with a comfortable buffer above it. Pages that use the
# `.. playground::` directive render the source code into the article body
# via a "Source" tab, so they typically clear this floor without extra prose.
THIN_PAGE_MIN_TEXT_LENGTH = 900

ALLOWLIST_FILENAME = 'thin_problem_pages_allowlist.txt'

PROBLEM_PAGE_PATTERN = re.compile(r'^[PEV]\d+\.html$')

PROBLEM_PAGE_DIRS = (
    'reference/compiler/problems',
    'reference/editor/problems',
    'reference/runtime/problems',
)


def _load_thin_page_allowlist():
    """Load docnames that are exempt from the thin-page check."""
    path = Path(__file__).parent / ALLOWLIST_FILENAME
    allowlist = set()
    with open(path, encoding='utf-8') as fp:
        for line in fp:
            line = line.split('#', 1)[0].strip()
            if line:
                allowlist.add(line)
    return allowlist


def _measure_article_text(html_path):
    """Return the length of the rendered <article> text for a built page."""
    from bs4 import BeautifulSoup
    with open(html_path, encoding='utf-8') as fp:
        soup = BeautifulSoup(fp, 'html.parser')
    article = soup.find('article')
    if article is None:
        return 0
    return len(' '.join(article.get_text().split()))


def check_problem_page_lengths(app, exception):
    """Fail the build when a problem-code page's article text is too thin.

    Search engines cluster near-duplicate pages and pick a canonical themselves,
    overriding the self-canonical Sphinx emits via html_baseurl. This check
    enforces a minimum amount of unique prose so each page is indexable on its
    own. Pre-existing thin pages are listed in thin_problem_pages_allowlist.txt;
    entries should be removed as the corresponding pages are expanded.
    """
    if exception:
        return

    from sphinx.util import logging
    logger = logging.getLogger(__name__)

    allowlist = _load_thin_page_allowlist()
    outdir = Path(app.outdir)

    seen_docnames = set()
    failures = []

    for subdir in PROBLEM_PAGE_DIRS:
        dir_path = outdir / subdir
        if not dir_path.exists():
            continue
        for html_path in sorted(dir_path.glob('*.html')):
            if not PROBLEM_PAGE_PATTERN.match(html_path.name):
                continue
            docname = f"{subdir}/{html_path.stem}"
            seen_docnames.add(docname)
            length = _measure_article_text(html_path)
            if length >= THIN_PAGE_MIN_TEXT_LENGTH:
                if docname in allowlist:
                    logger.warning(
                        f"{docname}: article text is now {length} characters "
                        f"(>= {THIN_PAGE_MIN_TEXT_LENGTH}); remove this entry "
                        f"from {ALLOWLIST_FILENAME}",
                        type='ironplc', subtype='thin_page_allowlist_stale',
                    )
                continue
            if docname in allowlist:
                continue
            failures.append((docname, length))

    stale_entries = sorted(d for d in allowlist if d not in seen_docnames)
    for docname in stale_entries:
        logger.warning(
            f"{ALLOWLIST_FILENAME} references {docname} but no such page was "
            f"built; remove the stale entry",
            type='ironplc', subtype='thin_page_allowlist_stale',
        )

    for docname, length in failures:
        logger.warning(
            f"{docname}: article text is only {length} characters "
            f"(minimum {THIN_PAGE_MIN_TEXT_LENGTH}). Thin pages cluster as "
            f"near-duplicates in search engines, which causes the "
            f"self-canonical to be ignored. Add an explanation of why the "
            f"rule exists, a second differentiated example, and a "
            f"'See Also' section linking to related problem codes and "
            f"language-reference pages.",
            type='ironplc', subtype='thin_problem_page',
        )


def setup(app):
    app.add_directive("problem-summary", ProblemSummary)
    app.add_directive("problem-index", ProblemIndex)

    app.connect('source-read', append_problem_feedback)
    app.connect('doctree-read', check_problem_page_title)
    app.connect('build-finished', generate_redirects)
    app.connect('build-finished', check_problem_page_lengths)

    return {
        'version': '0.3',
        'parallel_read_safe': True,
        'parallel_write_safe': True,
    }