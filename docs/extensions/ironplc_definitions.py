'''
Validates that each library definition's reference page matches its
definition file.

The source of truth is each bundled definition,
compiler/analyzer/resources/definitions/<name>.toml. Its page is
reference/compatibility-libraries/<slug>.rst, whose "Function Blocks" and
"Functions" list-tables give each entry's declaration:

* a function block row's first three cells are its name, its inputs and its
  outputs, each field written as ``NAME : TYPE`` and separated by commas;
* a function row's first cell is its signature,
  ``NAME(INPUT : TYPE, ...) : RETURNS``.

The build fails when a declaration on the page differs from its entry, when
the page names an entry the definition does not have, or when an entry has
no declaration on the page.
'''
import re
import tomllib
from pathlib import Path
from sys import exit

DEFINITIONS_DIR = Path('..') / 'compiler' / 'analyzer' / 'resources' / 'definitions'
PAGES_DIR = Path('reference') / 'compatibility-libraries'

ROW_START = re.compile(r'^\s*\* - (.*)$')
CELL_START = re.compile(r'^\s*- (.*)$')
LITERAL = re.compile(r'``([^`]+)``')


def page_slug(name):
    """Tc2_Standard -> tc2-standard."""
    return name.lower().replace('_', '-')


def fields(entries):
    return ', '.join(f'{field["name"]} : {field["type"]}' for field in entries)


def expected_blocks(definition):
    return {
        block['name']: (fields(block.get('inputs', [])), fields(block.get('outputs', [])))
        for block in definition.get('function_block', [])
    }


def expected_functions(definition):
    return {
        function['name']:
            f'{function["name"]}({fields(function.get("inputs", []))}) : {function["returns"]}'
        for function in definition.get('function', [])
    }


def section_rows(text, heading):
    """The rows of the first list-table under `heading`, header row left out.

    Each row is a list of cells; a cell's lines are joined with spaces.
    """
    lines = text.splitlines()
    try:
        start = next(i for i, line in enumerate(lines)
                     if line == heading and lines[i + 1].startswith('---'))
    except StopIteration:
        return None
    rows = []
    in_table = False
    for line in lines[start + 2:]:
        if line and not line[0].isspace() and in_table:
            break  # the next section
        if line.startswith('.. list-table::'):
            in_table = True
            continue
        if not in_table:
            continue
        row = ROW_START.match(line)
        if row:
            rows.append([row.group(1)])
            continue
        cell = CELL_START.match(line)
        if cell and rows:
            rows[-1].append(cell.group(1))
            continue
        if line.strip() and rows and not line.strip().startswith(':'):
            rows[-1][-1] += ' ' + line.strip()
    return rows[1:]


def literals(cell):
    return ', '.join(LITERAL.findall(cell))


def check_definition(srcdir, toml_path, problems):
    definition = tomllib.loads(toml_path.read_text())
    name = definition['name']
    page_rel = PAGES_DIR / f'{page_slug(name)}.rst'
    page = srcdir / page_rel
    if not page.exists():
        problems.append(f'{name} has no page at {page_rel}')
        return
    text = page.read_text()

    blocks = expected_blocks(definition)
    rows = section_rows(text, 'Function Blocks')
    if rows is None:
        rows = []
        if blocks:
            problems.append(f'{page_rel} has no "Function Blocks" section')
    documented = {}
    for row in rows:
        if len(row) < 3:
            problems.append(f'{page_rel}: function block row {row} has fewer than three cells')
            continue
        documented[literals(row[0])] = (literals(row[1]), literals(row[2]))
    compare(page_rel, 'function block', blocks, documented, problems)

    functions = expected_functions(definition)
    rows = section_rows(text, 'Functions')
    if rows is None:
        rows = []
        if functions:
            problems.append(f'{page_rel} has no "Functions" section')
    documented = {}
    for row in rows:
        signature = literals(row[0])
        documented[signature.split('(', 1)[0]] = signature
    compare(page_rel, 'function', functions, documented, problems)


def compare(page_rel, kind, expected, documented, problems):
    for name in sorted(expected.keys() - documented.keys()):
        problems.append(f'{page_rel}: {kind} {name} is in the definition but not on the page')
    for name in sorted(documented.keys() - expected.keys()):
        problems.append(f'{page_rel}: {kind} {name} is on the page but not in the definition')
    for name in sorted(expected.keys() & documented.keys()):
        if expected[name] != documented[name]:
            problems.append(
                f'{page_rel}: {kind} {name} is declared as {documented[name]!r} '
                f'on the page but {expected[name]!r} in the definition')


def validate_definitions(app, config):
    srcdir = Path(app.srcdir)
    definitions = sorted((srcdir / DEFINITIONS_DIR).glob('*.toml'))
    if not definitions:
        print(f'ironplc_definitions: no definitions found in {DEFINITIONS_DIR}; '
              'the source-of-truth location may have changed.')
        exit(1)
    problems = []
    for toml_path in definitions:
        check_definition(srcdir, toml_path, problems)
    if problems:
        print('ironplc_definitions: library definition pages disagree with '
              'their definitions:')
        for problem in problems:
            print(f'  {problem}')
        exit(1)


def setup(app):
    app.connect('config-inited', validate_definitions)
    return {
        'version': '0.1',
        'parallel_read_safe': True,
        'parallel_write_safe': True,
    }
