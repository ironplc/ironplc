"""
Writes which profiles, dialects and base sets have a feature, so that no page
does by hand.

A page asks the question, and the build fills in the names::

    which the :dialects-enabling:`--allow-persistent-var` enable

    Selected by the :profiles-selecting:`--policy-en-eno ordinary`.

    It is in the :base-sets-with:`ATAN2`.

Each role writes the names and the noun, such as "``codesys`` and ``twincat``
dialects". ``:profiles-selecting:`` takes more than one selection, separated by
commas, for the profiles that make all of them. ``:base-sets-with:`` takes a name the base set declares, or the form
it gives a function: ``extensible CONCAT``, ``two-input GT``.

``:option-values:`` lists every value of ``profile``, ``dialect`` or
``base-set``, and ``.. dialect-flags:: <dialect>`` every flag a dialect enables.

The answers come from ``profiles.json``, which a compiler test keeps equal to
the compiler (compiler/ironplc-cli/tests/docs_profiles.rs). Asking about
something that does not exist, or that nothing has, fails the build. So does a
page that lists profiles by hand.
"""

import json
from pathlib import Path

from docutils import nodes
from docutils.parsers.rst import Directive
from sphinx.util import logging

from ironplc_vendor_neutral import source_file

logger = logging.getLogger(__name__)

DATA_FILE = Path(__file__).parent / 'profiles.json'
DATA = json.loads(DATA_FILE.read_text(encoding='utf-8'))

PROFILES = [profile['name'] for profile in DATA['profiles']]
OPTION_VALUES = {
    'profile': PROFILES,
    'dialect': [dialect['name'] for dialect in DATA['dialects']],
    'base-set': [base_set['name'] for base_set in DATA['base_sets']],
}

# On each generated name, so that the check tells it from a hand-written one.
GENERATED = 'ironplc-generated'


def dialects_enabling(flag):
    return [d['name'] for d in DATA['dialects'] if flag in d['flags']]


def profiles_selecting(selections):
    wanted = [selection.split() for selection in selections.split(',')]
    return [p['name'] for p in DATA['profiles']
            if all(p['policies'].get(option) == alternative
                   for option, alternative in wanted)]


def base_sets_with(feature):
    return [b['name'] for b in DATA['base_sets']
            if feature in b['declares'] or feature in b['forms']]


def _literal(name):
    return nodes.literal(name, name, classes=[GENERATED])


def _joined(names, last):
    """`names` as nodes: "a", "a and b", "a, b and c"."""
    result = []
    for index, name in enumerate(names):
        if index:
            result.append(nodes.Text(last if index == len(names) - 1 else ', '))
        result.append(_literal(name))
    return result


def _role(find, noun):
    def role(name, rawtext, text, lineno, inliner, options=None, content=None):
        names = find(text)
        if not names:
            message = inliner.reporter.error(
                f'no {noun} has "{text}"; see {DATA_FILE.name} for what each has',
                line=lineno)
            return [inliner.problematic(rawtext, rawtext, message)], [message]
        plural = '' if len(names) == 1 else 's'
        return _joined(names, ' and ') + [nodes.Text(f' {noun}{plural}')], []
    return role


def option_values_role(name, rawtext, text, lineno, inliner, options=None, content=None):
    if text not in OPTION_VALUES:
        message = inliner.reporter.error(
            f'"{text}" is not one of {", ".join(OPTION_VALUES)}', line=lineno)
        return [inliner.problematic(rawtext, rawtext, message)], [message]
    return _joined(OPTION_VALUES[text], ', '), []


class DialectFlags(Directive):
    """Every flag a dialect enables, as one paragraph."""
    required_arguments = 1

    def run(self):
        name = self.arguments[0]
        flags = next((d['flags'] for d in DATA['dialects'] if d['name'] == name), None)
        if flags is None:
            raise self.error(f'"{name}" is not a dialect')
        paragraph = nodes.paragraph()
        paragraph += [nodes.strong('', 'Enables:'), nodes.Text(' ')]
        if flags:
            paragraph += _joined(sorted(flags), ', ')
        else:
            paragraph += nodes.Text('nothing beyond strict IEC 61131-3 (no extensions)')
        paragraph += nodes.Text('.')
        return [paragraph]


def _written_profiles(paragraph):
    return {
        literal.astext() for literal in paragraph.findall(nodes.literal)
        if literal.astext() in PROFILES and GENERATED not in literal['classes']
    }


def check_written_lists(app, exception):
    """Fails the build when a page lists profiles by hand."""
    if exception:
        return
    srcdir = Path(app.srcdir).resolve()
    reported = set()
    for docname in sorted(app.env.found_docs):
        doctree = app.env.get_doctree(docname)
        for paragraph in doctree.findall(nodes.paragraph):
            names = _written_profiles(paragraph)
            if len(names) < 2:
                continue
            file, line = source_file(paragraph, doctree, srcdir)
            if (file, line) in reported:
                continue
            reported.add((file, line))
            logger.warning(
                f'{", ".join(sorted(names))} are listed by hand, which goes out '
                f'of date. Generate the list with a role from '
                f'docs/extensions/ironplc_profiles.py.',
                location=f'{srcdir / file}:{line}',
                type='ironplc', subtype='written_profiles',
            )


def setup(app):
    app.add_role('dialects-enabling', _role(dialects_enabling, 'dialect'))
    app.add_role('profiles-selecting', _role(profiles_selecting, 'profile'))
    app.add_role('base-sets-with', _role(base_sets_with, 'base set'))
    app.add_role('option-values', option_values_role)
    app.add_directive('dialect-flags', DialectFlags)
    app.connect('build-finished', check_written_lists)
    # A page with a generated list is read again when the data changes.
    app.add_config_value('ironplc_profiles_data', DATA, 'env')
    return {
        'version': '0.1',
        'parallel_read_safe': True,
        'parallel_write_safe': True,
    }
