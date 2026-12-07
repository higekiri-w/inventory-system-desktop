#!/usr/bin/env python3
"""SPEC-MERGE-EVIDENCE / MG-D5..D8, MG-D13. Owner-operated PR evidence; gh + stdlib only."""
import argparse
import base64
import copy
import difflib
import json
import os
from pathlib import Path
import re
import shlex
import subprocess
import sys
import tempfile
import unicodedata
from urllib.parse import quote

REPO = 'higekiri-w/inventory-system-desktop'
# ponytail: D-150 (2). The repository's name before the GitHub rename (TD-598). Only validate_record's `repo`
# check reads it; every record the helper writes is built with repo=REPO, so the next write renames it. The origin,
# PR, CI, author and writer checks accept REPO/OWNER only. Remove it when D-150's Revisit condition holds.
LEGACY_REPO = 'kosei-w90607/inventory-system-desktop'
OWNER = REPO.split('/')[0]
MARKER = '<!-- inventory-workflow-v1 -->'
POLICY = '.github/merge-gate-ruleset.json'
SHA = re.compile(r'[0-9a-f]{40}\Z')
OUTCOMES = {'pending', 'pass', 'fail', 'not-required'}
# D-107 (3): blockers name the next review to record, not only the stale record.
FRESH_BROAD = ('broad Plan contract changed; fresh broad required: record --review-stage broad at the current head'
               ' (a closure cannot carry this broad)')
BROAD_REQUIRED = ('broad required: record --review-stage broad at the current head until it has Final Review Minimum audits'
                  ' (no usable broad on the server; a closure cannot replace it)')
# MG-D13: the only paths a sync may regenerate. They are exactly the paths the hosted drift checks
# re-derive from source (scripts/ci/classify-changes.sh `generated` case, .github/workflows/ci.yml
# `rust_drift` job). Kept as a constant, never parsed from the classifier; src/routeTree.gen.ts is untracked.
TRACEABILITY = 'docs/function-design/90-traceability.md'
GENERATED = frozenset({'src/lib/bindings.ts', TRACEABILITY})
# MG-D13 / D-154: the frontend test files a lane hand may touch on the manual reuse route (src/test/**,
# src/**/*.test.ts, src/**/*.test.tsx; `**` is zero or more directories). A constant, never parsed from the
# classifier. Under ROUTES only a basename starting with `-` counts (ROUTE_IGNORE).
# ponytail: "these files never enter the app's JS runtime modules" rests on the route generator's default
# routeFileIgnorePrefix `-` and on no app code importing a test file. Their effect on the generated CSS (the
# Tailwind scanner reads class literals in any file) is not checked here; the B closure looks at it (TD-714).
# Revisit when tsr.config.json changes the ignore prefix or the routes directory, when app code imports a test
# file, when the CSS scanner's source setting changes, or when a separate Rust test directory is to be taken.
TEST_FILES = re.compile(r'src/(?:test/.+|(?:.+/)?[^/]*\.test\.tsx?)')
ROUTES, ROUTE_IGNORE = 'src/routes/', '-'
# MG-D13 / D-144: tail appends of parallel lanes may conflict here; only the union result is accepted.
UNION = 'docs/decision-log.md'
CODE_FLAGS = ('rust', 'frontend', 'env', 'unknown')
# D-145 (4): old packets (with a Phase line) keep their written minimum and gates; new packets derive them.
OLD_FIELDS = {'Risk', 'Plan Commit', 'Amendments', 'Final Review Minimum', 'Human Gate'}
NEW_FIELDS = {'Risk', 'Plan Commit', 'Amendments'}
PACKET = re.compile(r'docs/plans/\d{4}-\d\d-\d\d-[^/]*\.md')
APPROVE = 'scripts/plan-approve.sh'
# D-145 (8): the no-packet route (R0..R2) never takes migrations or dependencies.
MIGRATION = re.compile(r'src-tauri/src/db/(migration|migration_tx|schema_v[^/]*)\.rs')
DEPENDENCIES = frozenset({'package.json', 'package-lock.json', '.npmrc'})
# D-185 (S2): the protected scope, defined here only. A name is (the file holding its markers, the headings that
# enclose the start marker, 'section' when the pair wraps the whole body of the last heading or 'item'). Docs mark
# a region with line-head `<!-- protected:NAME -->` ... `<!-- /protected -->`; a marker outside these files protects
# nothing and is never read.
AGENTS, WORKFLOW_DOC = 'AGENTS.md', 'docs/DEV_WORKFLOW.md'
MANUAL_DOC, MERGE_DOC = 'docs/AGENT_OPERATING_MANUAL.md', 'docs/agent-guidance/merge-evidence.md'
PROTECTED = {
    'merge-via-helper': (AGENTS, ('## Working Rules',), 'item'),
    'no-weakening-tests': (AGENTS, ('## Working Rules',), 'item'),
    'no-patching-boundaries': (AGENTS, ('## Working Rules',), 'item'),
    'approval-boundaries': (AGENTS, ('## Decision and Approval Boundaries',), 'section'),
    'safety': (AGENTS, ('## Safety',), 'section'),
    'npm-supply-chain': (AGENTS, ('## npm 供給網ガード（D-030）',), 'section'),
    'r2-boundary-question': (WORKFLOW_DOC, ('## Risk Tiers', '### Risk ごとの最小の流れ'), 'item'),
    'plan-fixing': (WORKFLOW_DOC, ('## Workflow State',), 'item'),
    'no-direct-merge': (WORKFLOW_DOC, ('## Workflow State',), 'item'),
    'relay-as-data': (WORKFLOW_DOC, ('## Workflow State',), 'item'),
    'fail-closed': (WORKFLOW_DOC, ('## Workflow State',), 'item'),
    'stop-cases': (WORKFLOW_DOC, ('## Workflow State',), 'item'),
    'irreversible-finding': (WORKFLOW_DOC, ('## Review Rules',), 'item'),
    'plan-review-count': (WORKFLOW_DOC, ('## Review Rules',), 'item'),
    'final-review-count': (WORKFLOW_DOC, ('## Review Rules',), 'item'),
    'writer-not-approver': (WORKFLOW_DOC, ('## Review Rules',), 'item'),
    'l3': (WORKFLOW_DOC, ('## L3',), 'section'),
    'independence': (MANUAL_DOC, ('## 3. Role Assignment（役割割当の制約とAvailability）',), 'item'),
    'stale-evidence': (MERGE_DOC, ('## 状態と非CI記録',), 'item'),
}
DEFINED = frozenset(file for file, _, _ in PROTECTED.values())
# D-185 (S2, TD-1114 / TD-1115): code that guards the boundary by machine changes only on the packet route.
# Gated Amendment 2 (TD-1123 / TD-1124): instruction files the agents load besides the root AGENTS.md (a defined
# file) and the root CLAUDE.md (an entry file), and every `.claude/rules/` with the `.claude` or `.claude/rules`
# that may stand as a symlink for it, in any directory and any case.
PROTECTED_PATH = re.compile(r'scripts/(pr-gate\.py|plan-approve\.sh|check-env-safety\.sh|check-workflow-git\.sh'
                            r'|ci/classify-changes\.sh|ci/check-required-jobs\.sh)'
                            r'|\.github/(workflows/.+|merge-gate-ruleset\.json)'
                            r'|\.codex/bin/.+|(?!(?:AGENTS|CLAUDE)\.md\Z)(?i:(?:.+/)?(?:agents(?:\.override)?|claude(?:\.local)?)\.md'
                            r'|(?:.+/)?\.claude(?:/(?:rules|agents|hooks)(?:/.+)?|/settings(?:\.local)?\.json)?|.+/\.codex(?:/.+)?)')
RETRY = '再実行し、続くなら取得の原因を直す'
HEADING = re.compile(r'(#{1,6}) (?!(?:.*[ \t])?#+$)\S.*')  # D-185 (S2): the one heading form a defined file takes
# D-186 (S1): the raw HTML starts the 4 defined files hold outside their marker lines (`git grep -ohE
# '<[A-Za-z/!?][^>]*>?'` over them, 2026-12-08); none names an HTML element. Adding one is R3: a changed line never
# holds a raw HTML start, so the no-packet route cannot.
PLACEHOLDERS = ('<P3 だけと裁定した pointer>', '<REVIEWED_HEAD>', '<SHA>', '<active な packet>', '<candidate>', '<outcome>',
                '<package>', '<packet>', '<path>', '<ref>', '<reviewer の REVIEWED_HEAD>', '<scope>', '<type>')
RAW_HTML = re.compile(r'<[A-Za-z/!?]')  # every CommonMark inline raw HTML (tag, comment, declaration...) starts so
COMMENT = re.compile(r'<!-- [^<>]* -->')  # one-line comment, the markers included; no `<!-->` or `--!>` close inside
FENCE_OPEN = re.compile(r'(```|~~~)[A-Za-z0-9_-]*')
LIST_MARK = re.compile(r'(?:[-*+]|[0-9]{1,9}[.)]) (?=[^ ])')  # peeled only with exactly one space and text after it
PLAIN = '変えてよい行は普通の文・表の行・list の項目・空行で、生 HTML を含まない'
# D-186 (S4b): skill and command files, whose head (frontmatter) may carry hooks and tool permissions.
HEADED = re.compile(r'(?i:(?:.+/)?skill\.md|(?:.+/)?\.claude/commands/.*\.md)')
HEAD_LINE = re.compile(r'(?:name|description|version): [^\s|>].*')
# Gated Amendment 2: a base behind main shows a region main's R3 changed as a difference.
BODY, SYNC = '印の範囲の本文が違う', 'main を取り込んでいなければ先に同期する'
READ = ('modified', 'changed', 'unchanged')  # statuses whose defined file is read and compared
BODY_RISK = re.compile(r'Risk: (R[0-2])（目視: (要|不要)）')
REPORT_HEAD = re.compile(r'REVIEWED_HEAD=([0-9a-f]{40})')
# D-145 (6): a lane commit may keep L3 and review only when the classifier sees docs and nothing else.
NON_DOCS = ('rust', 'rust_drift', 'frontend', 'env', 'generated', 'traceability', 'workflow', 'unknown')
# D-154: a path with any of these flags is outside the set a lane hand may touch on the manual reuse route.
OUTSIDE = ('rust', 'env', 'generated', 'workflow', 'unknown')
# D-154: the one place that states what the B closures look at; the helper names it and never restates it.
B_RULE = '`docs/agent-guidance/merge-evidence.md` の「manualの使い回し」の B'


class GateError(Exception):
    def __init__(self, message, code=1):
        super().__init__(message)
        self.code = code


def require(condition, message, code=1):
    if not condition:
        raise GateError(message, code)


def command(argv, *, data=None, binary=False, status=False):
    # status=True: exit 0/1 is a verdict (merge-tree conflict, is-ancestor) returned with stdout; others fail.
    try:
        result = subprocess.run(argv, input=data, capture_output=True, text=not binary, check=False)
    except OSError:
        raise GateError(f'command unavailable: {argv[0]}', 2) from None
    require(result.returncode in ((0, 1) if status else (0,)), f'command failed: {argv[0]} (exit {result.returncode})', 2)
    return (result.returncode, result.stdout) if status else result.stdout


def git(*args, binary=False, status=False):
    return command(['git', *args], binary=binary, status=status)


def changed(left, right):
    # MG-D13: renames count on both sides, so a rename into a generated path is a deletion elsewhere.
    # D-186 (S2): NUL-separated bytes, decoded path by path; text mode would turn a CR inside a name into a LF.
    output = git('diff', '--name-only', '--no-renames', '-z', left, right, '--', binary=True)
    return {path.decode() for path in output.split(b'\0') if path}


def classify(classifier, paths):
    # D-185 (S2) / D-186 (S2): the classifier reads paths line by line, so every route stops a path that is not one line.
    broken = sorted({path for path in paths if path.splitlines() != [path]})
    require(not broken, f'1 行として読めない path {", ".join(map(repr, broken))}。path の名を 1 行で読める名に直す')
    output = command(['bash', '-c', classifier, 'classify-changes', '--files-from-stdin'], data='\n'.join(paths)+'\n')
    flags = dict(line.split('=', 1) for line in output.splitlines())
    expected = set('rust rust_drift frontend docs env generated traceability workflow unknown'.split())
    require(set(flags) == expected and all(v in ('true','false') for v in flags.values()), 'invalid main classifier', 2)
    return flags


def outside(classifier, paths):
    """D-154: the paths outside the set (docs except gate documents, and frontend test files), each judged alone
    by the current main classifier. TEST_FILES only excuses frontend / traceability / rust_drift.
    ponytail: one classifier process per path (about 4 ms each); batch it when a sync brings thousands of paths."""
    def inside(path):
        flags = classify(classifier, [path])
        if any(flags[flag] == 'true' for flag in OUTSIDE):
            return False
        if TEST_FILES.fullmatch(path):
            return not path.startswith(ROUTES) or path.rpartition('/')[2].startswith(ROUTE_IGNORE)
        return flags['docs'] == 'true' and flags['frontend'] == 'false'
    return [path for path in paths if not inside(path)]


def unique_object(pairs):
    result = dict(pairs)
    require(len(result) == len(pairs), 'duplicate JSON fields', 2)
    return result


def decode_json(text):
    return json.loads(text, object_pairs_hook=unique_object)


def api(path, *, method='GET', payload=None, pages=False):
    argv = ['gh', 'api', '--hostname', 'github.com', '-X', method,
            '-H', 'Accept: application/vnd.github+json', path]
    if pages:
        argv += ['--paginate', '--slurp']
    if payload is not None:
        argv += ['--input', '-']
    try:
        return decode_json(command(argv, data=json.dumps(payload) if payload is not None else None))
    except (ValueError, TypeError):
        raise GateError('invalid GitHub JSON', 2) from None


def sha(value):
    require(isinstance(value, str) and SHA.fullmatch(value), 'invalid full SHA', 2)
    return value


def pointer(value):
    require(isinstance(value, str) and value.strip() and '\n' not in value and '\r' not in value,
            'evidence/run/model must be a nonempty public single-line pointer', 2)
    return value


def keys(value, required, optional=()):
    require(isinstance(value, dict) and set(required) <= value.keys() <= set(required) | set(optional),
            'invalid record fields', 2)


def evidence(values):
    require(isinstance(values, list), 'evidence must be an array', 2)
    for value in values:
        pointer(value)


def audit(value):
    keys(value, {'model', 'run_ref', 'evidence'})
    pointer(value['model']); pointer(value['run_ref']); evidence(value['evidence'])
    require(value['evidence'], 'audit evidence missing')


def validate_record(value, pr):
    keys(value, {'version', 'repo', 'pr', 'head', 'base', 'review', 'manual', 'r4'})
    require(type(value['version']) is int and value['version'] == 1 and value['repo'] in (REPO, LEGACY_REPO)
            and type(value['pr']) is int and value['pr'] == pr, 'record belongs to another repo/PR', 2)
    sha(value['head']); sha(value['base'])
    review = value['review']
    keys(review, {'outcome', 'broad', 'closure'})
    require(review['outcome'] in OUTCOMES, 'unknown review outcome', 2)
    broad, closure = review['broad'], review['closure']
    if broad is not None:
        keys(broad, {'head', 'base', 'plan_commit', 'amendments', 'audits'})
        sha(broad['head']); sha(broad['base'])
        if broad['plan_commit'] is not None:
            sha(broad['plan_commit'])
        require(isinstance(broad['amendments'], list), 'invalid amendments', 2)
        for item in broad['amendments']:
            sha(item)
        require(isinstance(broad['audits'], list), 'invalid audits', 2)
        for item in broad['audits']:
            audit(item)
        refs = [item['run_ref'] for item in broad['audits']]
        require(len(refs) == len(set(refs)), 'duplicate audit run_ref')
    if closure is not None:
        # MG-D13: an audited closure {head, base, audit} or a helper sync closure {head, base, sync_from}, never both.
        form = 'sync_from' if isinstance(closure, dict) and 'sync_from' in closure else 'audit'
        keys(closure, {'head', 'base', form})
        sha(closure['head']); sha(closure['base'])
        require(broad is not None, 'closure needs the broad it continues')
        if form == 'audit':
            audit(closure['audit'])
            require(closure['audit']['run_ref'] not in [a['run_ref'] for a in broad['audits']], 'closure must be an independent run')
        else:
            sha(closure['sync_from'])
    if review['outcome'] == 'not-required':
        require(broad is None and closure is None, 'unneeded review must have null audits')
    for kind in ('manual', 'r4'):
        result = value[kind]
        keys(result, {'outcome', 'evidence'}, {'source_head', 'reuse_approval'} if kind == 'manual' else ())
        require(result['outcome'] in OUTCOMES, 'unknown outcome', 2)
        evidence(result['evidence'])
        require(result['outcome'] != 'pass' or result['evidence'], f'{kind} pass needs evidence')
        # MG-D13: source_head alone is A (code-free sync); with reuse_approval it is B. Approval alone is incomplete.
        require('reuse_approval' not in result or 'source_head' in result, 'incomplete manual reuse')
        if 'source_head' in result:
            sha(result['source_head'])
            require(result['outcome'] == 'pass', 'only passed manual evidence may be reused')
        if 'reuse_approval' in result:
            pointer(result['reuse_approval'])
    return value


def markdown(text):
    text = re.sub(r'<!--.*?-->', '', text, flags=re.S)
    return re.sub(r'(?m)^(```|~~~).*?^\1[^\n]*$', '', text, flags=re.S)


def workflow_fields(text):
    text = markdown(text)
    sections = re.findall(r'^## Workflow State\s*\n(.*?)(?=^## |\Z)', text, flags=re.M | re.S)
    require(len(sections) == 1, 'packet Workflow State missing/ambiguous')
    # Spaces stay on the key's line; an empty value keeps the key so presence checks see it.
    pairs = re.findall(r'^- ([^:\n]+):[ \t]*([^\n]*)', sections[0], flags=re.M)
    fields = dict(pairs)
    require(len(pairs) == len(fields), 'duplicate packet fields')
    return fields


def sections(text):
    """h2 sections outside code fences as {title: [raw body, ...]}; a duplicated title keeps every body.
    Trailing blank lines are the separator before the next heading, not the section's text."""
    found, title, body, fence = {}, None, [], None
    for line in text.splitlines(keepends=True):
        mark = re.match(r'(```|~~~)', line)
        if fence is None and mark:
            fence = mark[1]
        elif fence and line.startswith(fence):
            fence = None
        elif fence is None and line.startswith('## '):
            if title is not None:
                found.setdefault(title, []).append(''.join(body).rstrip('\n'))
            title, body = line[3:].strip(), []
            continue
        if title is not None:
            body.append(line)
    if title is not None:
        found.setdefault(title, []).append(''.join(body).rstrip('\n'))
    return found


def hidden(text):
    """D-186 (S1, S4b): whether text holds a control, format or separator character (Unicode C*, Z*) other than LF
    and the ASCII space: `\r`, tab, U+2028, U+3000, U+200B and the like hide or move line starts."""
    return any(char not in '\n ' and unicodedata.category(char)[0] in 'CZ' for char in text)


def atx(line):
    """D-186 (S1): the HEADING match of a line as CommonMark reads it, trailing spaces dropped, or None. simple and
    regions both read headings here, so `## x ## ` (a closing sequence, then spaces) is a heading to neither."""
    return HEADING.fullmatch(line.rstrip(' '))


def fence_step(fence, line):
    """D-186 (S1): the one fence reading of simple and regions. fence is the open fence or None; returns the fence
    after line and its kind: 'out' outside a fence, 'fence' for the open, inner and close lines, and 'bad' for an inner
    line that 0..3 spaces and three fence characters start (a close to CommonMark or the old reading) but is not the
    exact three-character close.
    ponytail: markdown and sections keep their own reading (an info string closes there); they read packets, never a
    defined file, and changing them would move packet parsing. Join them when a packet must be in the simple form."""
    if fence is None:
        return (line[:3], 'fence') if FENCE_OPEN.fullmatch(line) else (None, 'out')
    if line == fence:
        return None, 'fence'
    return fence, 'bad' if re.match(' {0,3}' + fence, line) else 'fence'


def plain(line):
    """D-186 (S1): a line that starts no Markdown block. Blank (ASCII spaces), or 0..3 spaces and, with every list
    marker that one space and text follow peeled off, a body starting with a letter (L*), a digit (N*) that starts no
    list marker, `|`, `[`, `(`, one backtick, or `**` and text; never `]:`, `<!--` or `-->` anywhere."""
    if ']:' in line or '<!--' in line or '-->' in line:
        return False
    if not line.strip(' '):
        return True
    body = line.lstrip(' ')
    if len(line) - len(body) > 3:
        return False
    while mark := LIST_MARK.match(body):
        body = body[mark.end():]
    kind = unicodedata.category(body[0])[0]
    return (kind == 'L' or kind == 'N' and not re.match(r'\d{1,9}[.)](?:\s|$)', body) or body[0] in '|[('
            or re.match(r'`(?!`)|\*\*[^*\s]', body) is not None)


def simple(text):
    """D-186 (S1): None when text is in the simple form, else (line number, line) of the first line outside it. No
    hidden character; outside fences a plain line, a HEADING, or a one-line comment (the markers among them); raw HTML
    starts outside comments only as PLACEHOLDERS; fences open unindented with a bare info, close with exactly the
    three characters, and close before the end."""
    fence, opened = None, None
    for number, line in enumerate(text.split('\n'), 1):
        if hidden(line):
            return number, line
        was, (fence, kind) = fence, fence_step(fence, line)
        if was is None and fence:
            opened = number, line
        if kind == 'bad':
            return number, line
        if kind == 'out' and not COMMENT.fullmatch(line) and (
                not (plain(line) or atx(line))
                or any(not any(line.startswith(word, at.start()) for word in PLACEHOLDERS) for at in RAW_HTML.finditer(line))):
            return number, line
    return opened if fence else None


def plain_change(old, new):
    """D-186 (S1): why a defined file changed on the no-packet route goes to R3, or None. Base (old) and head (new) are
    whole in the simple form, and every line the line diff adds or removes is plain without a raw HTML start."""
    for version, text in (('base', old), ('head', new)):
        found = simple(text)
        if found:
            return f'{version} の版の {found[0]} 行目 {found[1]!r} が単純な形でない（{PLAIN}）'
    before, after = old.split('\n'), new.split('\n')
    for tag, i1, i2, j1, j2 in difflib.SequenceMatcher(None, before, after, autojunk=False).get_opcodes():
        for version, lines, start in (('base', before[i1:i2], i1), ('head', after[j1:j2], j1)):
            for number, line in enumerate(lines if tag != 'equal' else (), start + 1):
                if not plain(line) or RAW_HTML.search(line):
                    return f'{version} の {number} 行目 {line!r} は変えてよい行でない（{PLAIN}）'
    return None


def regions(path, text):
    """D-185 (S2): ({name: (headings, body)}, {headings: non-blank lines under them}) of a defined file, or a str
    naming the first broken marker. Every line-head marker counts, inside a code fence too (the safe side).
    A heading is a HEADING line outside fences (D-186 (S1): plain_change already holds both versions to the simple
    form); the one level-1 heading comes before the first level-2 one. A heading line counts in the bodies of the
    headings above it; a defined heading column met twice stops (a region could move under a same-named twin)."""
    found, bodies, stack, fence, name, start, body = {}, {}, (), None, None, (), []
    defined, seen, titles = {headings for file, headings, _ in PROTECTED.values() if file == path}, set(), 0
    for line in text.splitlines(keepends=True):
        bare = line.rstrip()
        if bare.startswith(('<!-- protected', '<!-- /protected')):
            opening = re.fullmatch(r'<!-- protected:([a-z0-9-]+) -->', bare)
            if bare == '<!-- /protected -->' and name:
                found[name], name = (start, ''.join(body)), None
            elif not opening or name:
                return f'印の形か対が崩れた（{bare}）'
            else:
                name, start, body = opening[1], stack, []
                if name not in PROTECTED:
                    return f'定義に無い名の印（{name}）'
                if name in found:
                    return f'同じ名の印が 2 つ以上（{name}）'
                if PROTECTED[name][:2] != (path, stack):
                    return f'印が定義の file・節の外（{name}）'
        elif name:
            body.append(line)
        fence, kind = fence_step(fence, line.rstrip('\n'))
        heading = kind == 'out' and atx(line.rstrip('\n'))
        if heading and len(heading[1]) == 1:
            titles += 1
            if titles > 1 or stack:
                return f'見出し 1 は最初の見出し 2 より前に 1 つだけ（{bare}）'
            continue
        elif heading:
            stack = tuple(h for h in stack if len(h) - len(h.lstrip('#')) < len(heading[1])) + (bare,)
            if stack in defined and stack in seen:
                return f'定義の見出しが 2 つ以上（{" > ".join(stack)}）'
            seen.add(stack)
            for depth in range(1, len(stack)):
                bodies.setdefault(stack[:depth], []).append(bare)
            continue
        if bare:
            for depth in range(1, len(stack) + 1):
                bodies.setdefault(stack[:depth], []).append(bare)
    if name:
        return f'終わりの印が欠ける（{name}）'
    return found, bodies


def front(text):
    """D-186 (S4b): the head (frontmatter) of a skill or command file, by its characters: None when the file does not
    start with `---`; the text from the opening `---` line to the first `---` after it when that `---` is a whole
    line; False when the bounds are unclear (a BOM, a first line longer than `---`, the first `---` after it inside a
    value or indented, no close). Claude Code ends the head at the first `---` anywhere, so unclear bounds go to R3."""
    if not text.startswith(('---', '\ufeff')):
        return None
    end = text.find('---', 4)
    if not text.startswith('---\n') or end < 0 or text[end - 1] != '\n' or text[end + 3:end + 4] not in ('', '\n'):
        return False
    return text[:end + 3]


def protected_change(path, old, new):
    """D-185 (S2): why the protected regions of a defined file differ from base (old) to head (new), or None."""
    after, before = regions(path, new), regions(path, old)
    if isinstance(after, str):
        return after
    if isinstance(before, str):
        return f'base の版で{before}'
    for name, (file, headings, kind) in PROTECTED.items():
        if file != path:
            continue
        if name not in after[0]:
            return f'印が欠ける（{name}）'
        if after[0][name] != before[0].get(name):
            return f'{BODY}（{name}）'
        lines = after[1].get(headings, [])
        if kind == 'section' and (lines[:1] != [f'<!-- protected:{name} -->'] or lines[-1:] != ['<!-- /protected -->']):
            return f'印の対が節の本文全体を囲んでいない（{name}）'
    return None


def packet_format(text):
    """D-145 (4): an old packet carries a Phase line; the git history decides which form it must be (packet_form)."""
    return 'old' if 'Phase' in workflow_fields(text) else 'new'


def parse_packet(text, form=None):
    """form: the form packet_form read from git history; None trusts the Phase line (merged or archived packets)."""
    fields = workflow_fields(text)
    written = packet_format(text)
    if form is not None:
        require(form == written, 'new-form packet (added after scripts/plan-approve.sh) must not have a Phase line;'
                ' an old packet is never renamed or re-cut onto a new main' if form == 'new'
                else 'old-form packet (added before scripts/plan-approve.sh) needs its Phase line')
    required = OLD_FIELDS if written == 'old' else NEW_FIELDS
    require(required <= fields.keys() and all(fields[key] for key in required), 'packet fields missing/empty/duplicate')
    text = markdown(text)
    # Retired marker lines are optional; other extra lines (roles, Branch, the old Phase value) are not evaluated.
    require(fields.get('Evidence Mode', 'github') == 'github', 'Evidence Mode is retired; write github or omit it')
    require(not {'Reviewed Content HEAD', 'Final Exact-HEAD Evidence', 'Hosted CI Requirement'} & fields.keys(),
            'legacy fields in packet')
    require(fields['Risk'] in (('R2', 'R3', 'R4') if written == 'old' else ('R3', 'R4')),
            'invalid packet Risk' if written == 'old' else 'new-form packets are R3 or R4 (R2 takes the no-packet route)')
    risks = re.findall(r'^Risk: (R[0-4])\s*$', text, flags=re.M)
    require(risks == [fields['Risk']], 'packet Risk section mismatch')
    plan = fields['Plan Commit']
    if plan != 'pending':
        sha(plan)
    amendments = [] if fields['Amendments'] == 'none' else re.split(r'[,\s]+', fields['Amendments'])
    for item in amendments:
        sha(item)
    require(len(amendments) == len(set(amendments)), 'duplicate amendments')
    minimum = fields.get('Final Review Minimum')
    require(minimum is None or minimum in ('1', '2'), 'invalid review minimum')
    gates = fields['Human Gate'].split(',') if 'Human Gate' in fields else ['ready', 'merge']
    require(len(gates) == len(set(gates)) and {'ready', 'merge'} <= set(gates) <= {'ready', 'merge', 'manual', 'r4'},
            'Human Gate must explicitly include ready,merge')
    r4, manual = 'r4' in gates, 'manual' in gates
    if written == 'old':
        require(fields['Risk'] != 'R4' or (r4 and minimum == '2'), 'R4 gates missing')
        minimum = int(minimum)
        if fields['Phase'] in PRE_GATE:
            plan = 'pending'  # Final review C1: a pre-gate old packet is not approved, whatever its Plan Commit says
    else:
        # TD-484: R3 and R4 take 2; a written minimum only raises; written r4/manual are never dropped.
        minimum = max(2, int(minimum or 0))
        r4 = r4 or fields['Risk'] == 'R4'
        manual = manual or 'L3' in sections(text)
    return dict(risk=fields['Risk'], plan_commit=plan, amendments=amendments, minimum=minimum, manual=manual, r4=r4)


# An old packet still at one of these Phases is not approved even when it carries a SHA (the old helper's rule).
PRE_GATE = ('kickoff', 'spec-check', 'design', 'plan-draft', 'plan-gate')


def plan_texts(text, risk):
    """Every plan section present (the plan_sections names, both Ledger forms, R4 recovery headings)."""
    found = sections(text)
    names = ['Scope', 'Acceptance Criteria', 'Contract Ledger', 'Spec Contract', 'Trace Matrix']
    if risk == 'R4':
        names += [n for n in found if n == 'Data Safety' or 'Recovery' in n or 'Rollback' in n]
    return {name: found[name] for name in names if name in found}


def plan_drift(path, approved_text, current_text, risk):
    """Final review C1 (D-145 (2)(7)): the plan sections must equal the latest approved snapshot; returns the refusal."""
    old, new = plan_texts(approved_text, risk), plan_texts(current_text, risk)
    names = sorted(name for name in set(old) | set(new) if old.get(name) != new.get(name))
    if not names:
        return None
    return (f'approved plan changed: 計画の節が承認の後に変わった（{", ".join(names)}）。計画の review を受け、'
            f'scripts/plan-approve.sh {path} --amend <REVIEWED_HEAD> で登録する')


def approval_state(path, text):
    """For the git check: ('pending', None) or ('approved', refusal or None) against the latest approved snapshot."""
    fields = workflow_fields(text)
    plan, amendments = fields.get('Plan Commit', 'pending'), fields.get('Amendments', 'none').strip()
    if plan == 'pending' or (packet_format(text) == 'old' and fields.get('Phase') in PRE_GATE):
        return 'pending', None
    ref = re.split(r'[,\s]+', amendments)[-1] if amendments not in ('', 'none') else plan
    approved = try_git('show', f'{ref}:{path}')
    if approved is None:
        return 'approved', f'{path}: 承認の版 {ref} の packet を読めない（git fetch origin）'
    return 'approved', plan_drift(path, approved, text, fields.get('Risk'))


def gate_conditions(text):
    """MN4: what an approval fixes. Old packets: the three written fields; new: Risk, the L3 section and written lines."""
    fields = workflow_fields(text)
    keys = ('Risk', 'Final Review Minimum', 'Human Gate')
    result = {key: fields.get(key) for key in keys}
    if packet_format(text) == 'new':
        result['L3 section'] = 'L3' in sections(markdown(text))
    return result


def plan_sections(text, risk):
    """D-145 (7): the plan sections H6/H7 compare byte for byte; None when one is missing or duplicated."""
    found = sections(text)
    names = ['Scope', 'Acceptance Criteria']
    names += ['Contract Ledger'] if 'Contract Ledger' in found or packet_format(text) == 'new' else ['Spec Contract', 'Trace Matrix']
    if risk == 'R4':
        if packet_format(text) == 'new':
            names += ['Recovery', 'Data Safety']
        else:
            names += [n for n in found if n == 'Data Safety' or 'Recovery' in n or 'Rollback' in n]
    if any(len(found.get(name, [])) != 1 for name in names):
        return None
    return {name: found[name][0] for name in names}


def l3_basis(text, read):
    """D-145 (6): the L3 criteria a manual pass answered; None when they cannot be compared.
    read(path) returns a repo file at the same version, or None when absent."""
    found = sections(text)
    if 'L3' in found:
        return ('L3', found['L3'])
    if packet_format(text) == 'new':
        return ('no manual',)
    plan = found.get('Test Plan', [])
    if len(plan) != 1:
        return None
    links = set(re.findall(r'\]\(((?:[^)]*/)?test-matrices/[^)]*\.md)\)|`([^`]*test-matrices/[^`]*\.md)`', plan[0]))
    paths = {a or b for a, b in links}
    if len(paths) != 1:
        return None
    path = paths.pop()
    path = os.path.normpath(path if path.startswith('docs/') else os.path.join('docs/plans', path))
    matrix = read(path)
    return None if matrix is None else ('Test Plan', plan[0], path, matrix)


def try_git(*args):
    """stdout of a git query, or None when git answers no (exit 1) or fails."""
    try:
        code, output = git(*args, status=True)
    except GateError:
        return None
    return output if code == 0 else None


def plan_origin(env_base=None):
    """D-145 (5): the start active packets are measured from; None when the branch has no lane commit."""
    head = (try_git('rev-parse', '--verify', '-q', 'HEAD^{commit}') or '').strip()
    require(head, '起点を解決できない: HEAD が無い（commit してから検査する）')
    start = None
    if env_base:
        start = (try_git('rev-parse', '--verify', '-q', f'{env_base}^{{commit}}') or '').strip()
        require(start, f'起点を解決できない: WORKFLOW_BASE_SHA {env_base} が無い（git fetch origin）')
    if not start or start == head:
        start = (try_git('rev-parse', '--verify', '-q', 'origin/main^{commit}') or '').strip()
        require(start, '起点を解決できない: WORKFLOW_BASE_SHA も origin/main も無い（git fetch origin か WORKFLOW_BASE_SHA を渡す。'
                'review の copy は git archive でなく git worktree add で作る）')
    bases = (try_git('merge-base', '--all', start, head) or '').split()
    require(len(bases) == 1, f'起点を決められない: {start} と HEAD の merge-base が一意でない（{len(bases)} 個）')
    return None if bases[0] == head else bases[0]


def active_packets(origin, names):
    """D-145 (5): dated packets in docs/plans that the origin tree does not have (packets this branch added)."""
    if origin is None:
        return []
    try:
        base = set(git('ls-tree', '-z', '--name-only', origin, 'docs/plans/').split('\0'))
    except GateError as error:
        raise GateError(f'起点 {origin} の tree を読めない（{error}）', 1) from None
    return sorted(name for name in names if PACKET.fullmatch(name) and name not in base)


def packet_form(path, origin, head='HEAD'):
    """D-145 (4): 'old' when the commit that first added path after origin has no scripts/plan-approve.sh in its parent."""
    adds = (try_git('log', '--no-renames', '--diff-filter=A', '--format=%H', f'{origin}..{head}', '--', path) or '').split()
    require(adds, f'{path}: 起点 {origin} の後で packet を足した commit が見つからない（commit してから検査する）')
    parents = (try_git('rev-list', '--parents', '-n', '1', adds[-1]) or '').split()[1:]
    require(parents, f'{path}: packet を足した commit {adds[-1]} に親が無く、形式を判定できない')
    # A shallow boundary looks like an add of every file with no parent in the graph, while the raw commit still
    # names its parents. Only this commit's ancestry matters (MG-D4: an unrelated shallow ref is not evidence).
    raw = re.findall(r'^parent ([0-9a-f]{40})$', try_git('cat-file', '-p', adds[-1]) or '', flags=re.M)
    require(raw == parents and try_git('cat-file', '-e', f'{parents[0]}^{{commit}}') is not None,
            f'{path}: packet を足した commit {adds[-1]} が shallow の境にあり、形式を判定できない（full history で取り直す）')
    listed = try_git('ls-tree', '--name-only', parents[0], '--', APPROVE)
    require(listed is not None, f'{path}: 親 {parents[0]} の tree を読めず、形式を判定できない（git fetch origin）')
    return 'new' if listed.strip() else 'old'


def workflow_scope(env_base, names):
    """For the bash checks: (origin or None, [(path, form)]) under the single active definition."""
    origin = plan_origin(env_base)
    return origin, [(path, packet_form(path, origin)) for path in active_packets(origin, names)]


def added_packets(items):
    """D-145 (5): the active packets among a PR's files, the dated packets it adds, renames or copies to (the base tree
    has none of them). Gate.requirements and Gate.prepush both read them here."""
    return {item['filename'] for item in items
            if item['status'] in ('added', 'renamed', 'copied') and PACKET.fullmatch(item['filename'])}


def body_line(pr):
    """R2N5: (line, risk, 要|不要) of the PR body's single Risk line outside HTML comments and fences."""
    lines = [line.strip() for line in markdown(pr.get('body') or '').replace('\r', '').splitlines()
             if line.strip().startswith('Risk:')]
    require(len(lines) == 1 and BODY_RISK.fullmatch(lines[0]),
            f'PR body needs exactly one line `Risk: R<0|1|2>（目視: 要|不要）` (found {len(lines)})')
    return (lines[0], *BODY_RISK.fullmatch(lines[0]).groups())


class Gate:
    docs_commits = ()  # lane docs commits the last sync_merges(docs=True) walked over (D-145 (6) C)
    # D-154, set by the reuse route (hands=True) only and always replaced, never added to in place:
    resolved = ()  # hand-resolved or hand-edited paths of the sync merges (inside the set)
    lane = ()  # paths of the lane commits that are not C (inside the set)
    closures = 2  # how many B closures the walked column asks for (D-185 (S6))
    migration = True  # whether the PR diff touches MIGRATION; unknown until requirements reads it (two closures)

    def __init__(self, args):
        self.args = args
        require(args.repo == REPO, 'unsupported repository', 2)
        remote = git('remote', 'get-url', 'origin').strip()
        require(remote in (f'git@github.com:{REPO}.git', f'git@github.com:{REPO}',
                           f'https://github.com/{REPO}.git', f'https://github.com/{REPO}'), 'origin repo mismatch', 2)
        self.root = Path(git('rev-parse', '--show-toplevel').strip()).resolve()
        self.endpoint = f'repos/{REPO}'

    def pr(self):
        pr = api(f'{self.endpoint}/pulls/{self.args.pr}')
        require(pr['number'] == self.args.pr and pr['base']['repo']['full_name'] == REPO
                and pr['head']['repo']['full_name'] == REPO and pr['base']['ref'] == 'main', 'PR repo/base mismatch')
        sha(pr['head']['sha']); sha(pr['base']['sha'])
        require(pr['state'] == 'open' or pr.get('merged'), 'PR is closed')
        return pr

    def contents(self, path, ref):
        value = api(f'{self.endpoint}/contents/{quote(path, safe="/")}?ref={sha(ref)}')
        require(isinstance(value, dict) and value.get('encoding') == 'base64' and isinstance(value.get('content'), str),
                'GitHub content unavailable', 2)
        try:  # GitHub wraps the base64 text with newlines
            return base64.b64decode(value['content'].replace('\n', ''), validate=True).decode()
        except ValueError as error:  # binascii.Error and UnicodeDecodeError
            raise GateError(f'GitHub content undecodable ({type(error).__name__})', 2) from None

    def requirements(self, pr):
        head, base = pr['head']['sha'], pr['base']['sha']
        # SPEC-WF-HARNESS5-D2: only the PR base's helper may judge the PR; a changed helper must not judge itself.
        require(self.contents('scripts/pr-gate.py', base).encode() == Path(__file__).read_bytes(),
                f'helper differs from base {base}; run: git fetch origin && git show {base}:scripts/pr-gate.py'
                f' > "${{TMPDIR:-/tmp}}/pr-gate-base.py" && python3 "${{TMPDIR:-/tmp}}/pr-gate-base.py" {shlex.join(sys.argv[1:])}')
        pages = api(f'{self.endpoint}/pulls/{self.args.pr}/files?per_page=100', pages=True)
        items = [item for page in pages for item in page]
        # GitHub lists at most 3000 files per PR; at the cap the diff may be truncated.
        require(0 < len(items) < 3000, 'PR diff unavailable or truncated')
        paths = [path for item in items for path in (item['filename'], item.get('previous_filename', item['filename']))]
        # Use current main, not the PR's classifier, to determine review requirements.
        classifier = self.contents('scripts/ci/classify-changes.sh', base)
        flags = classify(classifier, paths)
        # D-185 (S6): the lane diff decides the B closure count (reusable).
        self.migration = any(MIGRATION.fullmatch(path) for path in paths)
        # D-145 (5): the PR binds to the active packets it adds (absent from the base tree), never to merged
        # packets it edits; a packet leaves docs/plans only by moving to the same-named archive.
        active, leaving, moves, removed, written = added_packets(items), set(), set(), set(), set()
        for item in items:
            status, name = item['status'], item['filename']
            require(status in ('added','removed','modified','renamed','copied','changed','unchanged'), f'unknown PR file status: {status}', 2)
            if status == 'removed':
                removed.add(name)
            if status in ('added', 'modified'):
                written.add(name)
            if status == 'renamed':
                moves.add((item['previous_filename'], name))
                if PACKET.fullmatch(item['previous_filename']):
                    leaving.add(item['previous_filename'])
        leaving |= {name for name in removed if PACKET.fullmatch(name)}
        if self.args.packet:
            require(re.fullmatch(r'docs/plans/\d{4}-\d\d-\d\d-[A-Za-z0-9_-]+\.md', self.args.packet), 'invalid packet path', 2)
            require(active | leaving == {self.args.packet} and self.args.packet in active,
                    'PR diff must touch exactly the --packet active packet')
            packet_text = self.contents(self.args.packet, head)
            form = self.packet_form(self.args.packet, base, head)
            result = parse_packet(packet_text, form)
            if result['plan_commit'] != 'pending':
                approved_ref = result['amendments'][-1] if result['amendments'] else result['plan_commit']
                approved_text = self.contents(self.args.packet, approved_ref)
                approved = gate_conditions(approved_text)
                for field, value in gate_conditions(packet_text).items():
                    require(approved.get(field) == value, f'approved packet condition changed: {field}')
                drift = plan_drift(self.args.packet, approved_text, packet_text, result['risk'])
                require(not drift, drift)
        else:
            require(not active, 'R2+ active packet requires --packet')
            require(self.args.risk in ('R0','R1','R2') and self.args.manual in ('required','not-required'),
                    'no-packet route needs --risk R0|R1|R2 --manual required|not-required', 2)
            self.body_risk(pr)
            route = f'packet なしの道（{self.args.risk}）では通れない'
            stopped = sorted(p for p in paths if MIGRATION.fullmatch(p) or p in DEPENDENCIES)
            require(not stopped, f'{route}: migration・依存の変更 {", ".join(stopped)}。R3 の packet で起票する')
            # D-185 (S2): protected paths, and a defined file removed, renamed or added, stop before anything is read.
            hit = sorted({path for path in paths if PROTECTED_PATH.fullmatch(path)})
            require(not hit, f'{route}: 保護の path の変更 {", ".join(hit)}。R3 の packet で起票する')
            require(flags['unknown'] == 'false', f'{route}: classifier が未知の path を出した（unknown=true）。R3 の packet で起票する')
            moved = sorted({name for item in items if item['status'] not in READ for name in
                            (item['filename'], item.get('previous_filename') if item['status'] == 'renamed' else None)
                            if name in DEFINED})
            require(not moved, f'{route}: 印を持つ file の削除・rename・追加 {", ".join(moved)}。R3 の packet で起票する')
            self.protected(items, head, base, route)  # D-186 (S3): the R3 refusal comes before the R2 ones
            # D-185 (S3): R0/R1 take harness docs only; check code (set_full_areas) and other workflow files go to R2.
            if self.args.risk != 'R2':
                # Each path alone: a rule doc next to a Rust file is no check code. ponytail: one classifier process
                # per path (about 4 ms each), run only when the union hits; batch it when such PRs bring thousands.
                def check_code(path):
                    one = classify(classifier, [path])
                    return one['workflow'] == 'true' and one['rust'] == 'true'
                check = sorted({path for path in paths if check_code(path)}) if flags['workflow'] == flags['rust'] == 'true' else []
                require(not check, f'{route}: 検査の code の変更（workflow かつ rust）{", ".join(check)}。R2 で出す')
                other = [path for path in paths if not path.endswith('.md')]
                require(not other or classify(classifier, other)['workflow'] == 'false',
                        f'{route}: workflow=true の path で .md でない file。R2 で出す')
            # AR1: a merged packet may move to the same-named archive (the old closeout shape); a bare deletion stops.
            for packet in sorted(leaving):
                archive = 'docs/archive/plans/' + Path(packet).name
                require((packet, archive) in moves or (packet in removed and archive in written),
                        'packet leaving docs/plans must move to docs/archive/plans in this PR')
            result = dict(risk=self.args.risk, plan_commit=None, amendments=[], minimum=1 if self.args.risk == 'R2' else 0,
                          manual=self.args.manual == 'required', r4=False)
        if self.args.packet:  # D-185 (S3): the no-packet R2 keeps its one review whatever the classifier says
            double = result['risk'] == 'R4' or flags['workflow'] == 'true'
            require(not double or result['minimum'] == 2, 'required Double Audit minimum is 2')
        return result

    def protected(self, items, head, base, route):
        """D-185 (S2): with the head tree read first, stop on a case-only twin of an added path or of its parent
        directories, on a changed defined file that is not a regular file, on any changed path the head tree holds as
        a symlink or gitlink (D-186 (S4b)), on a defined file changed outside the plain form (D-186 (S1)), on a changed
        protected region, and on a changed head of a skill or command file (D-186 (S4b)). Only the changed defined,
        skill and command files are read, at base and head."""
        where = f'head の git tree@{head}'
        try:
            value = api(f'{self.endpoint}/git/trees/{head}?recursive=1')
        except GateError as error:
            raise GateError(f'{where} を取得できない（{error}）。{RETRY}', 2) from None
        entries = value.get('tree') if isinstance(value, dict) else None
        require(isinstance(entries, list) and all(isinstance(item, dict) and isinstance(item.get('path'), str)
                and isinstance(item.get('mode'), str) for item in entries), f'{where} の形が違う。{RETRY}', 2)
        require(value.get('truncated') is False, f'{where} が truncated で一覧が欠ける。{RETRY}', 2)
        modes = {item['path']: item['mode'] for item in entries}
        spellings = {}
        for path in modes:
            parts = path.split('/')
            for depth in range(1, len(parts) + 1):
                spellings.setdefault('/'.join(parts[:depth]).casefold(), set()).add('/'.join(parts[:depth]))
        twins = sorted({item['filename'] for item in items if item['status'] in ('added', 'copied', 'renamed')
                        for parts in [item['filename'].split('/')] for depth in range(1, len(parts) + 1)
                        if spellings.get('/'.join(parts[:depth]).casefold(), set()) - {'/'.join(parts[:depth])}})
        require(not twins, f'{route}: 大文字小文字だけ違う path を足す {", ".join(twins)}。R3 の packet で起票する')
        changed = sorted({item['filename'] for item in items if item['filename'] in DEFINED})
        odd = [path for path in changed if modes.get(path) != '100644']
        require(not odd, f'{route}: 印を持つ file が普通の file（mode 100644）でない {", ".join(odd)}。R3 の packet で起票する')
        # D-186 (S4b): only a regular file goes on, wherever it stands; a symlink or gitlink reads its target outside the
        # parent tree. A changed path the head keeps must be a regular file; a previous path is checked when it stays
        # as a non-directory (a directory there means the file left; its changed files are checked by their own names).
        kept = {item['filename'] for item in items if item['status'] != 'removed'}
        kept |= {item['previous_filename'] for item in items if modes.get(item.get('previous_filename'), '040000') != '040000'}
        irregular = sorted(name for name in kept if modes.get(name) not in ('100644', '100755'))
        require(not irregular, f'{route}: 普通の file（mode 100644・100755）でない {", ".join(irregular)}。'
                'symlink・gitlink の追加・付け替えほかは R3 の packet で起票する')
        for path in changed:
            old, new = self.text_at(path, base), self.text_at(path, head)
            # D-186 (S1): a base behind main shows main's lines as changed, so the sync hint follows here too.
            line = plain_change(old, new)
            require(not line, f'{route}: 保護の範囲 {path} の {line}。R3 の packet で起票する。{SYNC}')
            reason = protected_change(path, old, new)
            require(not reason, f'{route}: 保護の範囲 {path} の{reason}。R3 の packet で起票する'
                    + (f'。{SYNC}' if reason and reason.startswith(BODY) else ''))
        for item in items:
            path, status = item['filename'], item['status']
            if status in ('removed', 'unchanged') or not HEADED.fullmatch(path):
                continue
            new = front(self.text_at(path, head))
            if status in ('modified', 'changed'):
                old = front(self.text_at(path, base))
                why = '頭の区切りが曖昧' if new is False or old is False else '頭が base と違う' if old != new else None
            else:  # added, or the new path of a rename or a copy: whatever it was before
                why = '頭の区切りが曖昧' if new is False else '頭に許さない行' if new and (
                    hidden(new) or not all(HEAD_LINE.fullmatch(line) for line in new.split('\n')[1:-1])) else None
            require(not why, f'{route}: {path} の{why}（skill・command の頭は name・description・version の 1 行の値だけ）'
                    '。R3 の packet で起票する' + (f'。{SYNC}' if why == '頭が base と違う' else ''))

    def text_at(self, path, ref):
        try:
            return self.contents(path, ref)
        except GateError as error:
            raise GateError(f'{path}@{ref} を取得できない（{error}）。{RETRY}', 2) from None

    def body_risk(self, pr):
        """R2N5: the PR body's single Risk line must say what --risk and --manual say."""
        line, risk, seen = body_line(pr)
        manual = 'required' if seen == '要' else 'not-required'
        require((risk, manual) == (self.args.risk, self.args.manual),
                f'PR body says {line} but the helper was given --risk {self.args.risk} --manual {self.args.manual}')

    def packet_form(self, path, base, head):
        """D-145 (4) on the PR's own history: the form of the packet's first add after the base."""
        origin = (try_git('merge-base', base, head) or '').strip()
        require(origin, f'{path}: PR の base {base} と head {head} が手元に無い。run git fetch origin', 2)
        return packet_form(path, origin, head)

    def server_record(self):
        pages = api(f'{self.endpoint}/issues/{self.args.pr}/comments?per_page=100', pages=True)
        records = [item for page in pages for item in page if MARKER in item.get('body', '')]
        require(len(records) <= 1, 'multiple workflow records')
        if not records:
            return None
        item = records[0]
        require(item['user']['login'] == OWNER, 'invalid workflow record author')
        match = re.fullmatch(re.escape(MARKER) + r'\n```json\n(.*?)\n```\n?', item['body'], flags=re.S)
        require(match is not None, 'malformed workflow record', 2)
        value = validate_record(decode_json(match[1]), self.args.pr)
        return dict(id=item['id'], body=item['body'], updated_at=item['updated_at'], record=value)

    def snapshot(self, *, clean=False):
        pr = self.pr()
        requirements = self.requirements(pr)
        server = self.server_record()
        if clean:
            require(requirements['plan_commit'] != 'pending', 'Plan Gate incomplete: Plan Commit is pending (scripts/plan-approve.sh)')
            require(not git('status', '--porcelain', '--untracked-files=normal').strip(), 'capture requires clean checkout')
            require(git('rev-parse', 'HEAD').strip() == pr['head']['sha'], 'local HEAD differs from PR')
            for ref in (pr['base']['sha'], requirements['plan_commit'], *requirements['amendments']):
                if ref:
                    git('cat-file', '-e', f'{sha(ref)}^{{commit}}')
        require(self.same_pr(pr, self.pr()), 'head/base changed during observation')
        return dict(version=1, repo=REPO, pr=self.args.pr, head=pr['head']['sha'], base=pr['base']['sha'],
                    packet=self.args.packet, requirements=requirements, server=server), pr

    @staticmethod
    def same_pr(left, right):
        return all(left[k]['sha'] == right[k]['sha'] for k in ('head','base'))

    def validate_review(self, record, req, head, base):
        review = record['review']
        if not req['minimum']:
            require(review['outcome'] == 'not-required', 'R0/R1 review must be explicitly not-required')
            return
        require(review['outcome'] == 'pass', 'review not passed')
        broad = review['broad']
        require(broad is not None and len(broad['audits']) >= req['minimum'], 'broad audits below minimum')
        require(self.plan_same(broad, req, head), FRESH_BROAD)
        closure = review['closure']
        if (broad['head'], broad['base']) == (head, base):
            require(closure is None, 'current broad must have null closure')
        else:
            require(closure is not None and (closure['head'], closure['base']) == (head, base), 'current closure missing')

    def sync_merges(self, origin, head, base, docs=False, hands=False):
        """MG-D13 sync-only condition: head reaches origin by first parents through sync merges and
        generated-only regenerations. Returns the merges oldest first as (merge, first, second, merge_base).
        docs=True (D-145 (6) C) also passes 1-parent lane commits whose --no-renames paths the base classifier
        sees as docs only; then the head needs no merge when the source already holds the base.
        hands=True (D-154, the manual reuse route only) also passes lane hands inside the set: hand-resolved merge
        paths go to self.resolved, the paths of lane commits that are not C go to self.lane."""
        merges, commit, self.docs_commits = [], head, []
        if hands:
            self.resolved, self.lane, self.closures = set(), set(), 2
        while commit != origin:
            parents = git('rev-list', '--parents', '-n', '1', commit).split()[1:]
            if len(parents) == 2:
                merges.append(self.sync_merge(commit, *parents, base, hands))
            else:
                require(len(parents) == 1, f'commit {commit} is neither a sync merge nor a regeneration; source {origin} not reached')
                lane = sorted(changed(parents[0], commit) - GENERATED)
                if lane and (docs or hands):
                    classifier = self.contents('scripts/ci/classify-changes.sh', base)
                    flags = classify(classifier, lane) if docs else {}
                    other = [flag for flag in NON_DOCS if flags.get(flag) == 'true']
                    if docs and not other:
                        self.docs_commits.append(commit)
                    else:
                        require(hands, f'lane commit {commit} after source {origin} is not docs only ({", ".join(other)}):'
                                f' {", ".join(lane)}')
                        out = outside(classifier, lane)
                        require(not out, f'lane commit {commit} after source {origin} changes paths outside the reusable set'
                                f'（集合の外。docs と frontend の test の file でない）: {", ".join(out)}')
                        self.lane = {*self.lane, *lane}
                    lane = []
                require(not lane, f'lane commit {commit} after source {origin} changes {", ".join(lane)}')
            commit = parents[0]
        if merges:
            require(merges[0][2] == base, f'last sync merge {merges[0][0]} takes {merges[0][2]}, not the current base {base}; sync again')
        else:
            # Without a merge only lane commits are taken (C, or the set on the reuse route), as before D-154.
            require(docs or (hands and self.lane), f'no sync merge between source {origin} and head {head}')
            code, _ = git('merge-base', '--is-ancestor', base, origin, status=True)
            require(code == 0, f'base が進んだ。先に同期する: source {origin} does not hold the current base {base}')
        return merges[::-1]

    def sync_merge(self, commit, first, second, base, hands=False):
        """One sync merge of the column. hands=True (D-154, the manual reuse route only) takes hand-resolved or
        hand-edited paths inside the set into self.resolved; the default refuses every such path."""
        code, _ = git('merge-base', '--is-ancestor', second, base, status=True)
        require(code == 0, f'merge {commit} takes {second}, which is not in main (not an ancestor of base {base})')
        bases = git('merge-base', '--all', first, second).split()
        require(len(bases) == 1, f'merge {commit} has an ambiguous merge-base ({len(bases)} bases)')
        _, output = git('-c', 'merge.directoryRenames=false', 'merge-tree', '--write-tree', '--name-only', '-z',
                        first, second, binary=True, status=True)
        fields = [field.decode() for field in output.partition(b'\0\0')[0].split(b'\0') if field]  # bytes, as in changed
        require(fields and SHA.fullmatch(fields[0]), 'command failed: git merge-tree (no tree)', 2)
        paths = changed(fields[0], commit) | set(fields[1:])
        if UNION in paths:
            union = git('merge-file', '-p', '--union', '--object-id', f'{first}:{UNION}', f'{bases[0]}:{UNION}',
                        f'{second}:{UNION}', binary=True)
            if union == git('cat-file', 'blob', f'{commit}:{UNION}', binary=True):
                paths.discard(UNION)
            else:  # the reuse route judges a non-union result like any other hand-resolved path
                require(hands, f'merge {commit} resolves {UNION} differently from the union of both sides')
        lane = sorted(paths - GENERATED)
        if hands and lane:
            out = outside(self.contents('scripts/ci/classify-changes.sh', base), lane)
            require(not out, f'merge {commit} resolves or edits paths outside the reusable set'
                    f'（集合の外。docs と frontend の test の file でない）: {", ".join(out)}')
            self.resolved = {*self.resolved, *lane}
            lane = []
        require(not lane, f'merge {commit} differs from the automatic merge (conflict or edit) at {", ".join(lane)}')
        return commit, first, second, bases[0]

    @staticmethod
    def main_paths(merges):
        """The main-side paths of every sync merge (merge-base to second parent, both sides of a rename)."""
        return set().union(*(changed(merge_base, second) for _, _, second, merge_base in merges))

    def code_paths(self, merges, base):
        """MG-D13 code-free condition: main-side paths of every sync merge, classified by current main."""
        paths = sorted(self.main_paths(merges))
        if not paths:
            return []
        classifier = self.contents('scripts/ci/classify-changes.sh', base)
        touches = lambda names: any(classify(classifier, names)[flag] == 'true' for flag in CODE_FLAGS)
        if not touches(paths):
            return []
        return [path for path in paths if touches([path])] or paths

    def reusable(self, origin, head, base, docs=False, hands=False, risk=None):
        """Sync-only check from origin; returns the code paths the sync brings.
        hands=True (D-154, the manual reuse route only) takes lane hands inside the set and sets self.closures
        (D-185 (S6)): 2 when the lane is R4 or its PR diff (base to head) touches MIGRATION, else 1. This count
        never changes code_paths or the A condition."""
        try:
            merges = self.sync_merges(origin, head, base, docs, hands)
            if hands:  # an unnamed risk stays on the two-closure side
                self.closures = 1 if risk in ('R0', 'R1', 'R2', 'R3') and not self.migration else 2
            return self.code_paths(merges, base)
        except GateError as error:
            if error.code == 2:
                raise GateError(f'{error}; reuse undecidable: run git fetch origin and retry', 2) from None
            raise

    def docs_route(self, req):
        """D-145 (6): lane docs commits keep L3 and review only with a packet to compare, and never for R4."""
        return bool(self.args.packet) and req['risk'] != 'R4'

    def packet_at(self, ref, path=None):
        return try_git('show', f'{ref}:{path or self.args.packet}')

    def l3_change(self, source, head, skip_without_manual=False):
        """C1..C5 / RC1b: why the L3 basis differs between source and head, or None when it is the same."""
        old, new = self.packet_at(source), self.packet_at(head)
        if old is None or new is None:
            return f'packet {self.args.packet} unreadable at {source if old is None else head}; run git fetch origin'
        if skip_without_manual:
            try:
                needs = (parse_packet(old)['manual'], parse_packet(new)['manual'])
            except GateError as error:
                return f'packet unreadable ({error})'
            if needs == (False, False):
                return None
            if needs[0] != needs[1]:
                return 'manual の要否が版の間で変わった'
        bases = [l3_basis(text, lambda path, ref=ref: self.packet_at(ref, path)) for text, ref in ((old, source), (new, head))]
        if None in bases:
            return 'L3 の比較対象が取れない（`## L3` も `## Test Plan` も無い、Matrix の link が 1 本でない、または file が無い）'
        return None if bases[0] == bases[1] else 'L3 節が変わった（L3 の比較対象が byte で違う）'

    def plan_change(self, source, head, risk):
        """RC2 / GA1..GA4: None when the plan sections are byte-equal at source and head."""
        old, new = self.packet_at(source), self.packet_at(head)
        if old is None or new is None:
            return 'packet unreadable'
        try:
            left, right = plan_sections(old, risk), plan_sections(new, risk)
        except GateError as error:
            return f'packet unreadable ({error})'
        if left is None or right is None:
            return '計画の節が読めない（欠けているか重複している）'
        changed_names = [name for name in sorted(set(left) | set(right)) if left.get(name) != right.get(name)]
        return f'計画の節が変わった: {", ".join(changed_names)}' if changed_names else None

    def plan_same(self, broad, req, head):
        """The broad still covers the plan: same Plan contract, or (D-145 (7)) a later Gated Amendment that leaves
        the plan sections byte-equal, which asks for a closure instead of a fresh broad."""
        if (broad['plan_commit'], broad['amendments']) == (req['plan_commit'], req['amendments']):
            return True
        if not self.args.packet or broad['plan_commit'] != req['plan_commit'] \
                or req['amendments'][:len(broad['amendments'])] != broad['amendments']:
            return False
        return self.plan_change(broad['head'], head, req['risk']) is None

    def hands_l3(self, origin, source, head, base, docs):
        """D-154: with a packet, a column holding any lane hand (C commit, hand-resolved path, lane commit) since the
        L3 version needs that version's L3 basis; returns why it differs, or None. A lane without a packet has nothing
        to compare. The range is always source..head, the one nonci rechecks: a record whose own walk began later
        (origin, the old record's head, which keeps the approval and the closure count) walks the whole column on a
        copy, so an earlier reuse's hands still ask for the comparison and this gate's own walk stays as it is."""
        if not self.args.packet:
            return None
        walk = self
        if origin != source:
            walk = copy.copy(self)
            walk.reusable(source, head, base, docs=docs, hands=True)
        if walk.docs_commits or walk.resolved or walk.lane:
            return self.l3_change(source, head)
        return None

    def closure_words(self):
        return 'two sync closures' if self.closures == 2 else 'one sync closure'

    def review_lines(self, code):
        """D-154: the changes a B closure must read, one line per kind that has any, then the count and the rule."""
        kinds = (('手で解いた path', self.resolved), ('lane の commit の path', self.lane), ('取り込む main 側の code', code))
        lines = [f'{name}: {", ".join(sorted(paths))}' for name, paths in kinds if paths]
        return '\n'.join([*lines, f'closure {self.closures} 本が見るものと合否: {B_RULE}'])

    def cli(self, *extra):
        a = self.args
        scope = ['--packet', a.packet] if a.packet else ['--risk', a.risk or 'R0', '--manual', a.manual or 'required']
        return shlex.join(['python3', 'scripts/pr-gate.py', 'record', '--pr', str(a.pr), *scope, '--capture', a.capture, *extra])

    def carry_manual(self, old, snap):
        """MG-D13 A: carry the server manual pass to a new head, or stop before any write with the next step."""
        manual, head, base = old['manual'], snap['head'], snap['base']
        source = manual.get('source_head', old['head'])
        pending = self.cli('--kind', 'manual', '--outcome', 'pending', '--evidence', 'POINTER')
        require(old['head'] != head,
                f'base が進んだ。先に同期する: head {head} is unchanged but base moved from {old["base"]} to {base};'
                ' run git -c merge.directoryRenames=false merge origin/main, push, capture, then record. Nothing written')
        req = snap['requirements']
        try:
            docs = self.docs_route(req)
            code = self.reusable(old['head'], head, base, docs=docs, hands=True, risk=req['risk'])
            change = self.hands_l3(old['head'], source, head, base, docs)
            require(not change, change)
        except GateError as error:
            if error.code == 2:
                raise GateError(f'{error}; or redo L3: {pending}', 2) from None
            raise GateError(f'manual pass not reusable: {error}. Nothing written; next: redo L3: {pending}') from None
        if code or self.resolved or self.lane:
            # D-154: an approval on the old manual covered the changes before old['head'], never these.
            evidence = [item for value in manual['evidence'] for item in ('--evidence', value)]
            b = self.cli('--kind', 'manual', '--outcome', 'pass', *evidence, '--reuse-from', source, '--reuse-approval', 'POINTER')
            if self.resolved or self.lane:
                raise GateError('manual pass not carried: the lane changed paths after the L3 pass. Nothing written; next is one of:'
                                f' (B, needs the closures named below and the owner\'s one-line approval) {b} | (redo L3) {pending}\n'
                                + self.review_lines(code))
            raise GateError(f'manual pass not carried: the sync brings code {", ".join(code)}. Nothing written; next is one of:'
                            f' (B, needs {self.closure_words()} and the owner\'s one-line approval) {b} | (redo L3) {pending}')
        result = dict(outcome='pass', evidence=list(manual['evidence']), source_head=source)
        if 'reuse_approval' in manual:
            result['reuse_approval'] = manual['reuse_approval']
        return result

    def posted_reviews(self, head):
        return [r for page in api(f'{self.endpoint}/pulls/{self.args.pr}/reviews?per_page=100', pages=True) for r in page
                if r['commit_id'] == head and (r['body'] or '').strip()]

    def sync_closure(self, old, current, record, req, snap, docs=False):
        """MG-D13: the helper records {head, base, sync_from} instead of an audited closure for a code-free sync.
        docs=True (D-145 (6), --review-stage docs): lane docs commits judged P3-only, same plan sections and L3."""
        stage = 'docs' if docs else 'sync'
        closure_step = 'record --review-stage closure (監査の closure を要る)'
        require(not current, f'--review-stage {stage} works only in the first record at a new head (新しい head での最初の record'
                ' でだけ使える); a record at this head/base exists, so ' + closure_step)
        require(not docs or self.docs_route(req), '--review-stage docs needs an R3 --packet (R4 and the no-packet route take '
                + closure_step + ')')
        require(old and old['review']['outcome'] == 'pass', f'{stage} closure needs a passed review on the server record; ' + closure_step)
        broad = old['review']['broad']
        # A Gated Amendment needs an audited closure (D-145 (7)); the machine closures take the same Plan contract only.
        same = broad and (broad['plan_commit'], broad['amendments']) == (req['plan_commit'], req['amendments'])
        require(same or not (broad and self.plan_same(broad, req, snap['head'])),
                f'Gated Amendment after the broad with the same plan sections: a fresh broad is not needed; {closure_step}')
        require(same, FRESH_BROAD)
        closure = old['review']['closure']
        origin = broad['head'] if closure is None else closure.get('sync_from', closure['head'])
        bodies = self.posted_reviews(snap['head'])
        require(not bodies, f'the current head has {len(bodies)} PR reviews with a body; read each, then record --review-stage closure'
                f' --pr-reviews {len(bodies)}: ' + ', '.join(f"id={r['id']} submitted_at={r.get('submitted_at') or 'not-submitted'}" for r in bodies))
        try:
            code = self.reusable(origin, snap['head'], snap['base'], docs=docs)
        except GateError as error:
            if error.code == 2:
                raise
            raise GateError(f'{stage} closure not allowed: {error}; {closure_step}') from None
        require(not code, f'{stage} closure not allowed: the sync brings code {", ".join(code)}; {closure_step}')
        if docs:
            change = self.plan_change(origin, snap['head'], req['risk']) or self.l3_change(origin, snap['head'], True)
            require(not change, f'docs closure not allowed: {change}; {closure_step}')
        return dict(outcome='pass', broad=record['review']['broad'], closure=dict(head=snap['head'], base=snap['base'], sync_from=origin))

    def nonci(self, snap):
        server, req = snap['server'], snap['requirements']
        require(req['plan_commit'] != 'pending', 'Plan Gate incomplete')
        if not server and not req['minimum'] and not req['manual'] and not req['r4']:
            return
        require(server is not None, 'workflow record missing')
        record = server['record']
        if req['minimum']:
            # D-107 (3): the review to record outranks stale head/base and the outcome check.
            broad = record['review']['broad']
            require(broad is None or self.plan_same(broad, req, snap['head']), FRESH_BROAD)
            require(broad is not None, BROAD_REQUIRED)
        require((record['head'],record['base']) == (snap['head'],snap['base']), 'stale head/base in workflow record')
        self.validate_review(record, req, snap['head'], snap['base'])
        for kind in ('manual','r4'):
            require(record[kind]['outcome'] == ('pass' if req[kind] else 'not-required'), f'{kind} incomplete')
        # MG-D13: the source pass was checked against the server when recording; recheck the sync from its origin.
        manual, closure = record['manual'], record['review']['closure']
        docs = self.docs_route(req)
        if 'source_head' in manual:
            code = self.reusable(manual['source_head'], snap['head'], snap['base'], docs=docs, hands=True, risk=req['risk'])
            change = self.hands_l3(manual['source_head'], manual['source_head'], snap['head'], snap['base'], docs)
            require(not change, f"manual reuse from {manual['source_head']}: {change}")
            if 'reuse_approval' not in manual:
                hands = sorted({*self.resolved, *self.lane})
                require(not hands, f"manual reuse from {manual['source_head']} has lane changes without approval: {', '.join(hands)}")
                require(not code, f"manual reuse from {manual['source_head']} brings code without approval: {', '.join(code)}")
        if closure and 'sync_from' in closure:
            code = self.reusable(closure['sync_from'], snap['head'], snap['base'], docs=docs)
            require(not code, f"sync closure from {closure['sync_from']} brings code: {', '.join(code)}")
            change = self.docs_commits and (self.plan_change(closure['sync_from'], snap['head'], req['risk'])
                                            or self.l3_change(closure['sync_from'], snap['head'], True))
            require(not change, f"sync closure from {closure['sync_from']}: {change}")

    def rules(self, pr):
        desired = decode_json(self.contents(POLICY, pr['base']['sha']))
        require(desired['bypass_actors'] == [] and desired['enforcement'] == 'active'
                and desired['conditions']['ref_name'] == {'include':['refs/heads/main'], 'exclude':[]}, 'main policy invalid')
        effective = [r for page in api(f'{self.endpoint}/rules/branches/main?per_page=100', pages=True) for r in page]
        types = {r['type'] for r in effective}
        require({'pull_request','required_status_checks','deletion','non_fast_forward'} <= types, 'main protection missing')
        matched = False
        for rule in effective:
            if rule['type'] != 'required_status_checks':
                continue
            params = rule['parameters']
            if params.get('strict_required_status_checks_policy') is True and any(
                    c.get('context') == 'Merge gate' and c.get('integration_id') == 15368 for c in params['required_status_checks']):
                detail = api(f"{self.endpoint}/rulesets/{rule['ruleset_id']}")
                require(detail['bypass_actors'] == [], 'merge ruleset has bypass actors')
                require(detail['enforcement'] == 'active' and detail['target'] == 'branch', 'ruleset inactive')
                # MG-D1a: only observed, unmanaged defaults are removed from a copy.
                actual_rules = copy.deepcopy(detail['rules'])
                for actual, expected in zip(actual_rules, desired['rules']):
                    if actual['type'] == expected['type'] == 'pull_request':
                        params, configured = actual['parameters'], expected['parameters']
                        if 'required_reviewers' not in configured:
                            require(params.pop('required_reviewers', []) == [], 'unexpected default: required_reviewers')
                        if 'require_extra_approval_for_unattributed_changes' not in configured:
                            require(params.pop('require_extra_approval_for_unattributed_changes', True) is True,
                                    'unexpected default: require_extra_approval_for_unattributed_changes')
                for key in ('name','conditions','rules'):
                    actual = actual_rules if key == 'rules' else detail[key]
                    require(actual == desired[key], f'main ruleset drift: {key}')
                matched = True
        require(matched, 'strict GitHub Actions Merge gate missing')

    def ci(self, pr):
        pages = api(f"{self.endpoint}/actions/workflows/ci.yml/runs?head_sha={pr['head']['sha']}&per_page=100", pages=True)
        runs = [r for page in pages for r in page['workflow_runs'] if r['head_sha'] == pr['head']['sha']]
        require(runs, 'CI run absent; check same-head runs before recovery dispatch')
        run = max(runs, key=lambda r: (r['created_at'],r['id']))
        require(run['event'] in ('pull_request','workflow_dispatch') and run['path'] == '.github/workflows/ci.yml'
                and run['head_repository']['full_name'] == REPO and run['head_branch'] == pr['head']['ref'], 'wrong CI workflow/source')
        require(run['status'] == 'completed' and run['conclusion'] == 'success', 'latest CI is pending/failed')
        checks = [c for page in api(f"{self.endpoint}/check-suites/{run['check_suite_id']}/check-runs?per_page=100", pages=True) for c in page['check_runs']]
        gate = [c for c in checks if c['name'] == 'Merge gate']
        require(len(gate) == 1 and gate[0]['app']['id'] == 15368 and gate[0]['status'] == 'completed'
                and gate[0]['conclusion'] == 'success', 'Merge gate missing, skipped or wrong app')
        return run['html_url']

    def status(self):
        snap, pr = self.snapshot()
        blockers = []
        if snap['requirements']['plan_commit'] == 'pending':
            return dict(state='Plan Gate', blockers=['Plan Gate incomplete'],
                        next=f'Plan Review, then scripts/plan-approve.sh {self.args.packet} <REVIEWED_HEAD>')
        for check in (lambda: self.nonci(snap), lambda: self.rules(pr), lambda: self.ci(pr)):
            try:
                check()
            except GateError as error:
                if error.code == 2:
                    raise
                blockers.append(str(error))
        return dict(state='merged' if pr.get('merged') else ('Draft' if pr['draft'] else 'Ready'),
                    head=snap['head'], base=snap['base'], blockers=blockers,
                    next='resolve blockers' if blockers else ('owner Ready instruction' if pr['draft'] else 'owner merge instruction'))

    def capture(self):
        snap, _ = self.snapshot(clean=True)
        folder = self.root / '.local/pr-gate'
        require(git('check-ignore', '.local/pr-gate/capture.json').strip(), 'capture folder must be ignored')
        folder.mkdir(parents=True, exist_ok=True)
        with tempfile.NamedTemporaryFile(mode='w', prefix=f'pr-{self.args.pr}-', suffix='.json', dir=folder, delete=False) as target:
            json.dump(snap, target, ensure_ascii=False, indent=2)
        return dict(capture=target.name, next='independent review or required manual check')

    def record(self):
        args = self.args
        require(args.capture and args.kind and args.outcome, 'record needs capture, kind and outcome', 2)
        path = Path(args.capture).resolve()
        require(path.parent == self.root / '.local/pr-gate', 'capture must belong to this checkout', 2)
        captured = decode_json(path.read_text())
        snap, pr = self.snapshot(clean=True)
        require(captured == snap, 'capture/server/head/base changed; fresh capture required')
        req, server = snap['requirements'], snap['server']
        # MG-D13 / D-127: name the real reason before any other check or write.
        require(args.kind != 'review' or req['minimum'], 'R0/R1 lanes have no review record (--kind review needs a lane with review)', 2)
        old = server['record'] if server else None
        current = old and (old['head'],old['base']) == (snap['head'],snap['base'])
        if current:
            record = copy.deepcopy(old)
        else:
            record = dict(version=1, repo=REPO, pr=args.pr, head=snap['head'], base=snap['base'],
                          review=dict(outcome='pending' if req['minimum'] else 'not-required', broad=None, closure=None),
                          manual=dict(outcome='pending' if req['manual'] else 'not-required',evidence=[]),
                          r4=dict(outcome='pending' if req['r4'] else 'not-required',evidence=[]))
            if old and old['review']['broad']:
                broad=old['review']['broad']
                if self.plan_same(broad,req,snap['head']):
                    record['review']['broad']=copy.deepcopy(broad)
            # MG-D13 A: a manual record without --reuse-from writes its own manual, so it skips this check.
            if old and req['manual'] and old['manual']['outcome'] == 'pass' and args.kind != 'manual':
                record['manual']=self.carry_manual(old,snap)
        if args.kind == 'review' and args.review_stage in ('sync', 'docs'):
            docs = args.review_stage == 'docs'
            require(args.outcome == 'pass' and not (args.pass_model or args.run_ref or args.reviewed_head
                    or args.pr_reviews is not None) and (len(args.evidence) == 1 if docs else not args.evidence),
                    '--review-stage sync takes only --outcome pass (no --pass-model/--run-ref/--evidence/--reviewed-head/--pr-reviews);'
                    ' --review-stage docs also takes exactly one --evidence POINTER to the P3-only judgement', 2)
            if docs:
                pointer(args.evidence[0])
            record['review']=self.sync_closure(old,current,record,req,snap,docs)
            self.validate_review(record,req,snap['head'],snap['base'])
        elif args.kind == 'review':
            require(args.review_stage and args.pass_model and args.run_ref and args.evidence,
                    'review needs stage/model/run-ref/evidence', 2)
            # SPEC-WF-HARNESS5-D8: the audited head must be the captured head, for broad and closure alike.
            require(args.reviewed_head, 'review needs --reviewed-head', 2)
            require(sha(args.reviewed_head) == snap['head'],
                    'reviewed head differs from capture head; record the broad before pushing a fix, or audit the current head')
            # D-107 (4): before any write, the declared count must equal the reviewed head's PR reviews with a body.
            require(args.pr_reviews is not None and args.pr_reviews >= 0,
                    'review needs --pr-reviews (count of PR reviews with a body on the reviewed head)', 2)
            bodies = self.posted_reviews(snap['head'])
            require(len(bodies) == args.pr_reviews,
                    f'--pr-reviews {args.pr_reviews} but the reviewed head has {len(bodies)} PR reviews with a body; read each before recording: '
                    + ', '.join(f"id={r['id']} submitted_at={r.get('submitted_at') or 'not-submitted'}" for r in bodies))
            item=dict(model=pointer(args.pass_model),run_ref=pointer(args.run_ref),evidence=args.evidence)
            broad=record['review']['broad']
            if args.review_stage == 'broad':
                if broad is None or (broad['head'],broad['base']) != (snap['head'],snap['base']):
                    broad=dict(head=snap['head'],base=snap['base'],plan_commit=req['plan_commit'],amendments=req['amendments'],audits=[])
                broad['audits']=[a for a in broad['audits'] if a['run_ref'] != args.run_ref] + [item]
                record['review']=dict(outcome=args.outcome,broad=broad,closure=None)
            else:
                old_broad = old and old['review']['broad']
                require(not old_broad or self.plan_same(old_broad,req,snap['head']), FRESH_BROAD)
                require(server and broad and len(broad['audits']) >= req['minimum'], BROAD_REQUIRED)
                require((broad['head'],broad['base']) != (snap['head'],snap['base']), 'closure needs changed candidate')
                record['review']=dict(outcome=args.outcome,broad=broad,
                                      closure=dict(head=snap['head'],base=snap['base'],audit=item))
            if args.outcome == 'pass':
                self.validate_review(record,req,snap['head'],snap['base'])
        else:
            require(args.reuse_approval is None or args.reuse_from is not None, '--reuse-approval needs --reuse-from', 2)
            result=dict(outcome=args.outcome,evidence=args.evidence)
            if args.reuse_from:
                # MG-D13: B with --reuse-approval; explicit A (code-free) without it. A reused manual may be reused again.
                require(args.kind == 'manual' and args.outcome == 'pass' and old and old['manual']['outcome'] == 'pass', 'server manual pass required')
                source=old['manual'].get('source_head',old['head'])
                require(sha(args.reuse_from) == source and args.evidence == old['manual']['evidence'], 'manual source/evidence mismatch')
                docs=self.docs_route(req)
                code=self.reusable(old['head'],snap['head'],snap['base'],docs=docs,hands=True,risk=req['risk'])
                change=self.hands_l3(old['head'],source,snap['head'],snap['base'],docs)
                require(not change, f'manual pass not reusable: {change}')
                # D-154: only this record's own --reuse-approval approves the changes since old['head'].
                if args.reuse_approval is None:
                    require(not (self.resolved or self.lane), 'the lane changed paths after the L3 pass; this reuse needs'
                            ' --reuse-approval POINTER (B, after the closures named below and the owner\'s approval)\n'
                            + self.review_lines(code))
                    require(not code, f"the sync brings code {', '.join(code)}; --reuse-from alone needs a code-free sync"
                            f' (B: add --reuse-approval POINTER after {self.closure_words()} and the owner\'s approval)')
                approval=args.reuse_approval or old['manual'].get('reuse_approval')
                result['source_head']=source
                if approval:
                    result['reuse_approval']=pointer(approval)
            require(args.outcome != 'not-required' or not req[args.kind], f'{args.kind} is required')
            record[args.kind]=result
        validate_record(record,args.pr)
        require(api('user')['login'] == OWNER, 'record writer must be repository owner')
        require(self.same_pr(pr,self.pr()) and self.server_record() == server, 'PR/comment changed before write')
        body=MARKER+'\n```json\n'+json.dumps(record,ensure_ascii=False,indent=2)+'\n```'
        endpoint=f"{self.endpoint}/issues/comments/{server['id']}" if server else f'{self.endpoint}/issues/{args.pr}/comments'
        api(endpoint,method='PATCH' if server else 'POST',payload={'body':body})
        require(self.same_pr(pr,self.pr()), 'head/base changed during write; record is stale')
        require(self.server_record()['record'] == record, 'record read-back mismatch')
        return dict(recorded=args.kind,outcome=args.outcome,next='fresh capture before next record')

    def prepush(self):
        """D-186 (S5), called by scripts/pre-push.sh: stop a push over the remote head H of an open PR when the owner
        reported a review of H (an issue comment line REVIEWED_HEAD=H, normalized like report_head) on a lane with
        review (an active packet whose Plan Commit is a SHA, or no active packet and the PR body's Risk R2) and the
        record holds no audit of H (broad at H with an audit, or an audited closure at H). Fails closed."""
        head = sha(self.args.remote_head)
        # D-186 (S5): any base is read here (a stacked lane's PR passes without a report); Gate.pr's conditions
        # (base main, this repository) come at the record step, the only one that needs them.
        pr = api(f'{self.endpoint}/pulls/{self.args.pr}')
        require(pr['head']['sha'] == head, f'remote の head が動いた（PR の head {pr["head"]["sha"]}、push の前の remote'
                f' {head}）。git fetch して再実行する')
        pages = api(f'{self.endpoint}/issues/{self.args.pr}/comments?per_page=100', pages=True)
        reports = [item['html_url'] for page in pages for item in page if item['user']['login'] == OWNER
                   and any(line.strip() == f'REVIEWED_HEAD={head}' for line in (item.get('body') or '').splitlines())]
        if not reports:
            return dict(review_reports=0)
        require(try_git('cat-file', '-e', f'{head}^{{commit}}') is not None, f'remote の head {head} が手元に無い。git fetch して再実行する')
        files = [item for page in api(f'{self.endpoint}/pulls/{self.args.pr}/files?per_page=100', pages=True) for item in page]
        require(0 < len(files) < 3000, 'PR diff unavailable or truncated', 2)
        active = sorted(added_packets(files))
        require(len(active) < 2, f'active な packet が 2 つ以上（{", ".join(active)}）。1 つの PR の packet は 1 つ'
                '（Gate.requirements と同じ）')
        if active:
            if parse_packet(self.contents(active[0], head))['plan_commit'] == 'pending':
                return dict(review_reports=len(reports), lane='Plan Gate')
        else:
            if body_line(pr)[1] != 'R2':
                return dict(review_reports=len(reports), lane='no review')
        step = (f'H={head} の review の報告（{", ".join(reports)}）の監査を record してから push する: origin が GitHub の'
                f' repository の clean な checkout（例: 別の dir に git clone https://github.com/{REPO}.git して'
                f' git checkout --detach {head}。helper が PR の base と違えば base の版の helper）で capture・record し、'
                '元の checkout から push し直す（docs/agent-guidance/merge-evidence.md の record の段）')
        require(self.same_pr(pr, self.pr()), 'PR の head・base が読む間に動いた。git fetch して再実行する')
        try:
            server = self.server_record()
        except (GateError, ValueError, KeyError, TypeError) as error:
            raise GateError(f'record を読めない（{error}）。{step}') from None
        review = server['record']['review'] if server else {}
        broad, closure = review.get('broad'), review.get('closure')
        require(broad and broad['head'] == head and broad['audits'] or closure and closure['head'] == head
                and 'audit' in closure, f'record に H の監査が無い。{step}')
        return dict(review_reports=len(reports), recorded=head)

    def mutate(self, action):
        snap, pr=self.snapshot()
        require(not pr.get('merged'), 'PR already merged')
        self.nonci(snap)
        self.rules(pr)
        if action == 'ready':
            require(pr['draft'], 'PR already Ready')
        else:
            require(not pr['draft'], 'PR is Draft')
            self.ci(pr)
            require(pr['mergeable'] is True and pr['mergeable_state'] == 'clean', 'PR not merge-clean')
        require(self.same_pr(pr,self.pr()) and self.server_record() == snap['server'], 'head/base/record changed before mutation')
        if action == 'ready':
            command(['gh','pr','ready',str(self.args.pr),'--repo',REPO])
        else:
            command(['gh','pr','merge',str(self.args.pr),'--repo',REPO,'--squash','--match-head-commit',snap['head']])
        after=self.pr()
        require(self.same_pr(pr,after), 'head/base changed during mutation; revalidate')
        require((not after['draft']) if action == 'ready' else after.get('merged'), 'mutation did not complete')
        return dict(state=action,next='owner merge instruction' if action == 'ready' else 'done (no closeout PR)')


def report_head(path):
    """H11: the reviewer's report names the SHA it read in exactly one REVIEWED_HEAD=<40hex> line."""
    try:
        text = Path(path).read_text()
    except OSError:
        raise GateError(f'--report {path} unreadable', 2) from None
    lines = [line.strip() for line in text.splitlines() if line.strip().startswith('REVIEWED_HEAD')]
    require(len(lines) == 1 and REPORT_HEAD.fullmatch(lines[0]),
            f'--report needs exactly one line REVIEWED_HEAD=<40 lowercase hex> (found {len(lines)})', 2)
    return REPORT_HEAD.fullmatch(lines[0])[1]


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action',choices=('status','capture','record','ready','merge','prepush'))
    parser.add_argument('--pr',type=int,required=True)
    parser.add_argument('--repo',default=REPO)
    parser.add_argument('--packet',action='append')
    parser.add_argument('--risk',choices=('R0','R1','R2'))
    parser.add_argument('--manual',choices=('required','not-required'))
    parser.add_argument('--json',action='store_true')
    parser.add_argument('--capture')
    parser.add_argument('--kind',choices=('review','manual','r4'))
    parser.add_argument('--outcome',choices=sorted(OUTCOMES))
    parser.add_argument('--evidence',action='append',default=[])
    parser.add_argument('--review-stage',choices=('broad','closure','sync','docs'))
    parser.add_argument('--pass-model')
    parser.add_argument('--run-ref')
    parser.add_argument('--reviewed-head')
    parser.add_argument('--report',help='reviewer report file holding one REVIEWED_HEAD=<40hex> line')
    parser.add_argument('--pr-reviews',type=int)
    parser.add_argument('--reuse-from')
    parser.add_argument('--reuse-approval')
    parser.add_argument('--remote-head',help='prepush: the remote head of the pushed branch (D-186 (S5))')
    args=parser.parse_args()
    try:
        require(args.pr > 0, 'PR number must be positive', 2)
        require(not args.packet or len(args.packet) == 1, 'exactly one packet may be specified', 2)
        args.packet = args.packet[0] if args.packet else None
        if args.report is not None:
            require(args.reviewed_head is None, '--report and --reviewed-head are exclusive', 2)
            args.reviewed_head = report_head(args.report)
        gate=Gate(args)
        result=gate.mutate(args.action) if args.action in ('ready','merge') else getattr(gate,args.action)()
        print(json.dumps(result,ensure_ascii=False) if args.json else '\n'.join(f'{k}: {v}' for k,v in result.items()))
        return 0
    except GateError as error:
        print(f'pr-gate: {error}',file=sys.stderr)
        return error.code
    except (ValueError,KeyError,TypeError,OSError,AttributeError) as error:
        print(f'pr-gate: invalid input or API response ({type(error).__name__})',file=sys.stderr)
        return 2


if __name__ == '__main__':
    sys.exit(main())
