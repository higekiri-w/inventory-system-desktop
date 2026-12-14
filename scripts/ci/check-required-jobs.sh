#!/usr/bin/env bash
# SPEC-MERGE-EVIDENCE / MG-D2: GitHub's skipped/neutral must never make a required job green.
set -euo pipefail
python3 - <<'PY'
import json
import os
import sys

try:
    needs = json.loads(os.environ['NEEDS_JSON'])
    flags = needs['changes']['outputs']
    keys = {'rust', 'rust_drift', 'frontend', 'docs', 'env', 'generated', 'traceability', 'workflow', 'unknown'}
    if set(flags) != keys | {'doc_trace'} or any(value not in ('true', 'false') for value in flags.values()):
        raise ValueError('invalid classification')
    if flags['unknown'] == 'true' and any(flags[k] != 'true' for k in keys):
        raise ValueError('unknown path requires full fallback')
    if (flags['rust_drift'] == 'true') != any(flags[k] == 'true' for k in ('generated','traceability')):
        raise ValueError('inconsistent drift classification')
    light = flags['doc_trace'] == 'true'
    if light and {k for k in keys - {'workflow'} if flags[k] == 'true'} != {'docs', 'rust_drift', 'traceability'}:
        raise ValueError('inconsistent document-only classification')
    required = {
        'changes': True, 'docs': True,
        'rust_lint': flags['rust'] == 'true',
        'rust_test': flags['rust'] == 'true',
        'rust_drift': any(flags[k] == 'true' for k in ('rust', 'rust_drift', 'generated', 'traceability')),
        'frontend': flags['frontend'] == 'true',
        'env_safety': flags['env'] == 'true',
        'workflow': flags['workflow'] == 'true',
    }
    if set(needs) != set(required):
        raise ValueError('missing or unknown job')
    for job, selected in required.items():
        result = needs[job]['result']
        if result != 'success' and not (not selected and result == 'skipped'):
            raise ValueError(f'{job}: {result} (required={selected})')
    # D-190: a successful job alone does not prove its conditional steps ran.
    if required['rust_drift']:
        outcomes = needs['rust_drift']['outputs']
        for step in ('bindings', 'trace', 'doc_trace'):
            expected = 'success' if (step == 'doc_trace') == light else 'skipped'
            if outcomes[step] != expected:
                raise ValueError(f'rust_drift: expected {step}={expected}')
except (KeyError, TypeError, ValueError) as error:
    print(f'Merge gate blocked: {error}', file=sys.stderr)
    sys.exit(1)
print('Merge gate: all required jobs succeeded')
PY
