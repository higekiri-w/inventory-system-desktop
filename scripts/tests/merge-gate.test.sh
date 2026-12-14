#!/usr/bin/env bash
set -euo pipefail
# SPEC-MERGE-EVIDENCE / MG-D2: actual evaluator boundary, including every bad result.
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
python3 - <<'PY'
import copy
import json
import os
import subprocess

flags = dict.fromkeys('rust rust_drift frontend docs env generated traceability workflow unknown'.split(), 'false')
flags['docs'] = 'true'
flags['doc_trace'] = 'false'
needs = {name: {'result': 'skipped'} for name in ('rust_lint','rust_test','rust_drift','frontend','env_safety','workflow')}
needs.update(changes={'result':'success','outputs':flags}, docs={'result':'success'})
def run(data, expected):
    actual = subprocess.run(['bash','scripts/ci/check-required-jobs.sh'], env={**os.environ,'NEEDS_JSON':json.dumps(data)}, capture_output=True)
    assert (actual.returncode == 0) == expected, actual.stderr.decode()
run(needs, True)
data=copy.deepcopy(needs); data['changes']['outputs']['unknown']='true'; run(data,False)
for bad in ('failure','cancelled','skipped','neutral','pending','unknown',None):
    for job in ('changes','docs'):
        data=copy.deepcopy(needs); data[job]['result']=bad; run(data,False)
for job in needs:
    data=copy.deepcopy(needs); del data[job]; run(data,False)
for key in flags:
    for bad in ('', 'TRUE', True, None):
        data=copy.deepcopy(needs); data['changes']['outputs'][key]=bad; run(data,False)
    data=copy.deepcopy(needs); del data['changes']['outputs'][key]; run(data,False)
for job,flag in [('rust_lint','rust'),('rust_test','rust'),('rust_drift','rust_drift'),('frontend','frontend'),('env_safety','env'),('workflow','workflow')]:
    for bad in ('failure','cancelled','skipped','neutral','unknown',None):
        data=copy.deepcopy(needs); data['changes']['outputs'][flag]='true'; data[job]['result']=bad; run(data,False)
full=copy.deepcopy(needs)
full['changes']['outputs']=dict.fromkeys(flags,'true')
for job in full: full[job]['result']='success'
# MG-D2 / D-190: job success without the selected steps is not evidence.
full['changes']['outputs']['doc_trace']='false'
full['rust_drift']['outputs']={'bindings':'success','trace':'success','doc_trace':'skipped'}
light=copy.deepcopy(needs)
light['changes']['outputs'].update(doc_trace='true',rust_drift='true',traceability='true')
light['rust_drift'].update(result='success',outputs={'bindings':'skipped','trace':'skipped','doc_trace':'success'})
normal=copy.deepcopy(full)
normal['changes']['outputs']['unknown']='false'
run(normal,True)
normal['changes']['outputs']['rust_drift']='false'
run(normal,False)
policy=copy.deepcopy(light)
policy['changes']['outputs']['workflow']='true'
run(policy,False)
policy['workflow']['result']='success'
run(policy,True)
for route in (full,light):
    run(route,True)
    data=copy.deepcopy(route); del data['rust_drift']['outputs']; run(data,False)
    data=copy.deepcopy(route); data['rust_drift']['result']='skipped'; run(data,False)
    for step,result in route['rust_drift']['outputs'].items():
        data=copy.deepcopy(route); data['rust_drift']['outputs'][step]='skipped' if result=='success' else 'success'; run(data,False)
        if result=='success':
            data=copy.deepcopy(route); del data['rust_drift']['outputs'][step]; run(data,False)
for key in ('generated','rust','frontend','env','unknown','traceability','docs','rust_drift'):
    data=copy.deepcopy(light)
    for job in data: data[job]['result']='success'
    f=data['changes']['outputs']; f[key]='true' if f[key]=='false' else 'false'
    run(data,False)
print('PASS: merge-gate')
PY
