#!/usr/bin/env python3
"""SPEC-MERGE-EVIDENCE / MG-D1a, MG-D5..D8, MG-D13: synthetic fixtures, no GitHub mutation."""
import argparse
import base64
import contextlib
import copy
import importlib.util
import json
import os
from pathlib import Path
import re
import shlex
import subprocess
import sys
sys.dont_write_bytecode = True
import tempfile
import unittest
from unittest.mock import patch

ROOT=Path(__file__).resolve().parents[2]
spec=importlib.util.spec_from_file_location('pr_gate', ROOT/'scripts/pr-gate.py')
g=importlib.util.module_from_spec(spec); spec.loader.exec_module(g)
H='a'*40; B='b'*40; P='c'*40; OLD='d'*40
REQ=dict(risk='R3',plan_commit=P,amendments=[],minimum=2,manual=True,r4=True)
APPROVAL='https://example.invalid/owner'
# D-107 (3): literals from the packet's Boundary / Wire Contract, not from the helper.
FRESH_BROAD='broad Plan contract changed; fresh broad required: record --review-stage broad at the current head (a closure cannot carry this broad)'
# D-150: keep the pre-rename name independent of the helper for rejection tests.
LEGACY='kosei-w90607/inventory-system-desktop';LEGACY_LOGIN='kosei-w90607'
BROAD_REQUIRED='broad required: record --review-stage broad at the current head until it has Final Review Minimum audits (no usable broad on the server; a closure cannot replace it)'

def good_record():
    return dict(version=1,repo=g.REPO,pr=7,head=H,base=B,
                review=dict(outcome='pass',broad=dict(head=H,base=B,plan_commit=P,amendments=[],
                    audits=[dict(model=m,run_ref=m,evidence=[f'https://example.invalid/{m}']) for m in ('sonnet','opus')]),closure=None),
                manual=dict(outcome='pass',evidence=['https://example.invalid/manual']),
                r4=dict(outcome='pass',evidence=['https://example.invalid/approval']))

def args(**kw):
    value=dict(repo=g.REPO,pr=7,packet=None,risk='R0',manual='not-required',capture=None,
               kind='review',outcome='pass',review_stage='broad',pass_model='sonnet',run_ref='new',
               evidence=['https://example.invalid/result'],reuse_from=None,reuse_approval=None,reviewed_head=H,pr_reviews=0)
    return argparse.Namespace(**(value|kw))

class Records(unittest.TestCase):
    def setUp(self):
        self.gate=object.__new__(g.Gate); self.gate.args=args(); self.gate.endpoint='repos/'+g.REPO
        self.record=good_record()
        self.snap=dict(head=H,base=B,requirements=copy.deepcopy(REQ),server=dict(record=self.record))
    def test_valid_and_all_pending_gates(self):
        g.validate_record(self.record,7); self.gate.nonci(self.snap)
        for kind in ('review','manual','r4'):
            for outcome in ('pending','fail','not-required'):
                data=copy.deepcopy(self.snap); data['server']['record'][kind]['outcome']=outcome
                with self.subTest(kind=kind,outcome=outcome),self.assertRaises(g.GateError): self.gate.nonci(data)
    def test_stale_version(self):
        for key in ('head','base'):
            data=copy.deepcopy(self.snap);data['server']['record'][key]=OLD
            with self.assertRaises(g.GateError):self.gate.nonci(data)
    def test_plan_contract_change_reported_before_stale(self):
        # T1-1 / D-107 (3): a changed Plan contract is named before stale head/base.
        data=copy.deepcopy(self.snap);record=data['server']['record']
        record['head']=OLD;record['review']['broad']['amendments']=[OLD]
        with self.assertRaisesRegex(g.GateError,'^'+re.escape(FRESH_BROAD)+'$'):self.gate.nonci(data)
    def test_stale_without_contract_change_keeps_stale(self):
        # T1-4 / MG-D8: the same contract at an old head stays a stale record.
        data=copy.deepcopy(self.snap);data['server']['record']['head']=OLD
        with self.assertRaisesRegex(g.GateError,'^stale head/base in workflow record$'):self.gate.nonci(data)
    def test_broad_contract_and_minimum(self):
        for key,value in [('plan_commit',None),('plan_commit',OLD),('amendments',[OLD]),('audits',[])]:
            data=copy.deepcopy(self.snap);data['server']['record']['review']['broad'][key]=value
            with self.assertRaises(g.GateError): self.gate.nonci(data)
    def test_closure_required_for_head_or_base_change(self):
        for key in ('head','base'):
            data=copy.deepcopy(self.snap);data['server']['record']['review']['broad'][key]=OLD
            with self.assertRaises(g.GateError):self.gate.nonci(data)
            data['server']['record']['review']['closure']=dict(head=H,base=B,audit=dict(model='opus',run_ref='closure',evidence=['https://example.invalid/closure']))
            self.gate.nonci(data)
    def test_wire_fail_closed(self):
        mutants=[]
        for key,value in [('repo','other/repo'),('pr',True),('head','abc'),('version',2)]:
            data=copy.deepcopy(self.record);data[key]=value;mutants.append(data)
        for kind in ('manual','r4'):
            data=copy.deepcopy(self.record);data[kind]['evidence']=[];mutants.append(data)
        data=copy.deepcopy(self.record);data['review']['broad']['audits'][1]['run_ref']='sonnet';mutants.append(data)
        # MG-D13 (V3): source_head alone is the A shape; reuse_approval without source_head is incomplete.
        data=copy.deepcopy(self.record);data['manual']['reuse_approval']=APPROVAL;mutants.append(data)
        for data in mutants:
            with self.assertRaises(g.GateError):g.validate_record(data,7)
    def test_validate_legacy_reuse_record(self):
        # V1 / MG-D13: today's B record (source_head + reuse_approval) and the A shape (source_head) stay valid.
        for extra in (dict(source_head=OLD,reuse_approval=APPROVAL),dict(source_head=OLD)):
            data=copy.deepcopy(self.record);data['manual'].update(extra)
            with self.subTest(extra=sorted(extra)):self.assertEqual(g.validate_record(data,7),data)
        data['manual']['outcome']='pending'
        with self.assertRaises(g.GateError):g.validate_record(data,7)
    def test_validate_closure_shape_exclusive(self):
        # V4 / MG-D13: exactly one closure shape; the sync shape still needs its broad.
        audit=dict(model='opus',run_ref='closure',evidence=['https://example.invalid/closure'])
        for closure in (dict(head=H,base=B,audit=audit),dict(head=H,base=B,sync_from=OLD)):
            data=copy.deepcopy(self.record);data['review']['closure']=closure
            with self.subTest(ok=sorted(closure)):g.validate_record(data,7)
        for closure,broad in ((dict(head=H,base=B,audit=audit,sync_from=OLD),True),(dict(head=H,base=B),True),
                              (dict(head=H,base=B,sync_from='abc'),True),(dict(head=H,base=B,sync_from=OLD),False)):
            data=copy.deepcopy(self.record);data['review']['closure']=closure
            if not broad:data['review']['broad']=None
            with self.subTest(bad=sorted(closure),broad=broad),self.assertRaises(g.GateError):g.validate_record(data,7)
    def test_comment_author_duplicate_malformed(self):
        body=g.MARKER+'\n```json\n'+json.dumps(self.record)+'\n```'
        item=dict(id=1,user=dict(login=g.OWNER),body=body,updated_at='today')
        with patch.object(g,'api',return_value=[[item]]):self.assertEqual(self.gate.server_record()['record'],self.record)
        for items in ([item,item],[item|dict(user=dict(login='attacker'))],[item|dict(body=g.MARKER+'bad')]):
            with patch.object(g,'api',return_value=[items]),self.assertRaises(g.GateError):self.gate.server_record()
    def test_record_repo_requires_current_name(self):
        self.assertEqual(g.validate_record(self.record,7),self.record)
        for repo in (LEGACY,'someone/inventory-system-desktop','kosei-w90607/other'):
            data=copy.deepcopy(self.record);data['repo']=repo
            with self.subTest(repo=repo),self.assertRaisesRegex(g.GateError,'^record belongs to another repo/PR$'):g.validate_record(data,7)
    def test_record_author_legacy_login_rejected(self):
        # D-150 (1): the old login is not the owner; its MARKER comment is not a record.
        item=dict(id=1,user=dict(login=LEGACY_LOGIN),body=g.MARKER+'\n```json\n'+json.dumps(self.record)+'\n```',updated_at='today')
        with patch.object(g,'api',return_value=[[item]]),self.assertRaisesRegex(g.GateError,'^invalid workflow record author$'):
            self.gate.server_record()
    def test_pr_legacy_full_name_rejected(self):
        # D-150 (1): a PR whose base or head repo is the old name is not this repo's PR.
        def pr(base=g.REPO,head=g.REPO):
            return dict(number=7,state='open',base=dict(ref='main',sha=B,repo=dict(full_name=base)),head=dict(ref='feature',sha=H,repo=dict(full_name=head)))
        with patch.object(g,'api',return_value=pr()):self.assertEqual(self.gate.pr(),pr())
        for side in ('base','head'):
            with self.subTest(side=side),patch.object(g,'api',return_value=pr(**{side:LEGACY})):
                with self.assertRaisesRegex(g.GateError,'^PR repo/base mismatch$'):self.gate.pr()
    def test_ci_legacy_head_repository_rejected(self):
        # D-150 (1): a run from the old-name repo is not Merge gate evidence.
        def transport(repo):
            run=dict(id=10,head_sha=H,created_at='2026-11-09',event='pull_request',path='.github/workflows/ci.yml',head_repository=dict(full_name=repo),
                     head_branch='feature',status='completed',conclusion='success',check_suite_id=2,html_url='https://example.invalid/run')
            check=dict(name='Merge gate',app=dict(id=15368),status='completed',conclusion='success')
            return lambda path,**kw:[dict(workflow_runs=[run])] if '/runs?' in path else [dict(check_runs=[check])]
        pr=dict(head=dict(sha=H,ref='feature'))
        with patch.object(g,'api',side_effect=transport(g.REPO)):self.assertEqual(self.gate.ci(pr),'https://example.invalid/run')
        with patch.object(g,'api',side_effect=transport(LEGACY)),self.assertRaisesRegex(g.GateError,'^wrong CI workflow/source$'):self.gate.ci(pr)
    def test_r0_still_requires_explicit_manual(self):
        data=copy.deepcopy(self.snap); data['server']=None
        data['requirements'].update(minimum=0,r4=False,manual=True)
        with self.assertRaises(g.GateError):self.gate.nonci(data)
        data['requirements']['manual']=False;self.gate.nonci(data)
    def test_packet_schema(self):
        # T-H1: new template (no Evidence Mode / Execution Mode lines) is accepted and returns no mode.
        text='## Workflow State\n'+''.join(f'- {k}: {v}\n' for k,v in {
            'Phase':'implementing','Risk':'R3',
            'Plan Commit':P,'Amendments':'none','Coordinator':'owner','Writer':'codex',
            'Plan Reviewer':'opus','Final Reviewer':'sonnet','Final Review Minimum':'2','Human Gate':'ready,merge,manual'}.items())+'\n## Risk\nRisk: R3\n'
        parsed=g.parse_packet(text)
        self.assertEqual(parsed['minimum'],2)
        self.assertNotIn('mode',parsed)
        marker='- Phase: implementing'
        mutants=[(marker,'- Evidence Mode: legacy\n'+marker),(marker,'- Evidence Mode: mystery\n'+marker),
                 ('Final Review Minimum: 2','Final Review Minimum: 0'),('Human Gate: ready,merge,manual','Human Gate: none')]
        mutants+=[(marker,f'- {field}: required\n'+marker) for field in ('Reviewed Content HEAD','Final Exact-HEAD Evidence','Hosted CI Requirement')]
        # Valueless lines must not vanish: Evidence Mode at section end and mid-section, and an empty required field.
        mutants+=[('\n\n## Risk','\n- Evidence Mode:\n## Risk'),(marker,'- Evidence Mode:\n'+marker),('Amendments: none','Amendments:')]
        for source,dest in mutants:
            with self.subTest(dest=dest),self.assertRaises(g.GateError):g.parse_packet(text.replace(source,dest,1))
        # PH3 / D-145 (3): an old packet's Phase value and role lines are read but not evaluated (rewritten from the
        # Phase-enum, empty-role and pending-in-implementing rejections); pending only means the plan is not approved.
        for source,dest in (('Phase: implementing','Phase: local-verified'),('Writer: codex','Writer:'),('- Writer: codex\n',''),(P,'pending')):
            with self.subTest(accepted=dest):
                self.assertEqual(g.parse_packet(text.replace(source,dest,1))['risk'],'R3')
        fields=g.workflow_fields(text.replace(marker,'- Evidence Mode:\n'+marker,1))
        self.assertEqual((fields['Evidence Mode'],fields['Phase']),('','implementing'))
        # T-H2: old template lines are accepted and Execution Mode is not evaluated.
        for mode in ('fable-window','dual-vendor-no-fable','codex-only','waterfall（任意の文字列）'):
            with self.subTest(mode=mode):
                old=text.replace(marker,f'- Evidence Mode: github\n{marker}\n- Execution Mode: {mode}',1)
                self.assertEqual(g.parse_packet(old),parsed)

class RecordLifecycle(unittest.TestCase):
    setUp = Records.setUp
    # MG-D13: a server pass is carried (A) or reused with approval (B) at a synced head; closures follow.
    # real=False stubs the sync checks (H2/H3); real=True leaves them to the synthetic repo patched in by the caller.
    def exercise(self, old, kind='manual', outcome='pass', source=OLD, values=None, mutate_capture=False, captured_requirements=None,
                 head=H, base=B, req=REQ, approval=APPROVAL, stage='closure', reviews=(), real=False, login=g.OWNER, **extra):
        self.writes=[]
        with tempfile.TemporaryDirectory() as tmp:
            self.gate.root=Path(tmp)
            folder=Path(tmp)/'.local/pr-gate';folder.mkdir(parents=True)
            server=None if old is None else dict(id=1,body='previous',updated_at='before',record=copy.deepcopy(old))
            snap=dict(version=1,repo=g.REPO,pr=7,head=head,base=base,packet=None,requirements=req,server=server)
            capture=folder/'capture.json';capture.write_text(json.dumps(snap|dict(requirements=captured_requirements or req)))
            if mutate_capture and server:server['updated_at']='changed'
            self.gate.args=args(**dict(capture=str(capture),kind=kind,outcome=outcome,review_stage=stage,reviewed_head=head,
                reuse_from=source if kind=='manual' else None,reuse_approval=approval if source and kind=='manual' else None,
                evidence=values if values is not None else ['https://example.invalid/manual'])|extra)
            pr=dict(head=dict(sha=head),base=dict(sha=base))
            state={'server':server}
            def transport(path,method='GET',payload=None,**kwargs):
                if path=='user':return dict(login=login)
                if '/pulls/7/reviews' in path and method=='GET':return [list(reviews)]
                self.assertIn('/comments',path)
                self.writes.append(path)
                match=payload['body'].split('```json\n')[1].split('\n```')[0]
                state['server']=dict(id=1,body=payload['body'],updated_at='after',record=json.loads(match))
                return state['server']
            with contextlib.ExitStack() as stack:
                stack.enter_context(patch.object(self.gate,'snapshot',return_value=(snap,pr)))
                stack.enter_context(patch.object(self.gate,'pr',return_value=pr))
                stack.enter_context(patch.object(self.gate,'server_record',side_effect=lambda:state['server']))
                stack.enter_context(patch.object(g,'api',side_effect=transport))
                if not real:
                    stack.enter_context(patch.object(self.gate,'sync_merges',return_value=[]))
                    stack.enter_context(patch.object(self.gate,'code_paths',return_value=[]))
                self.gate.record()
            return state['server']['record']
    def previous(self):
        old=good_record();old['head']=OLD;old['review']['broad']['head']=OLD
        return old
    def test_reuse_then_closure_order(self):
        current=self.exercise(self.previous())
        self.assertEqual(current['manual']['source_head'],OLD)
        self.assertEqual(current['r4']['outcome'],'pending')
        self.assertEqual(current['review']['outcome'],'pending')
        complete=self.exercise(current,kind='review',source=None)
        self.assertEqual(complete['review']['closure']['head'],H)
        self.assertEqual(complete['manual']['outcome'],'pass')
    def test_source_record_missing_changed_or_not_pass(self):
        mutants=[None]
        for outcome in ('pending','fail','not-required'):
            old=self.previous();old['manual']['outcome']=outcome;mutants.append(old)
        for old in mutants:
            with self.assertRaises(g.GateError):self.exercise(old)
        with self.assertRaises(g.GateError):self.exercise(self.previous(),source=P)
        with self.assertRaises(g.GateError):self.exercise(self.previous(),values=['replaced'])
        with self.assertRaises(g.GateError):self.exercise(self.previous(),mutate_capture=True)
    def test_closure_first_carries_or_stops_and_keeps_b(self):
        # MG-D13 (replaces the closure-first loss): a code-free sync carries the manual pass (A); a code sync
        # stops the closure before any write, so B stays available on the untouched server record.
        current=self.exercise(self.previous(),kind='review',source=None)
        self.assertEqual(current['manual'],dict(outcome='pass',evidence=['https://example.invalid/manual'],source_head=OLD))
        with patch.object(self.gate,'sync_merges',return_value=[]),patch.object(self.gate,'code_paths',return_value=['src/app.ts']):
            with self.assertRaisesRegex(g.GateError,'src/app.ts'):self.exercise(self.previous(),kind='review',source=None,real=True)
        self.assertEqual(self.writes,[])
        self.assertEqual(self.exercise(self.previous())['manual']['reuse_approval'],APPROVAL)
    def test_old_shape_capture_requires_fresh_capture(self):
        # T-H7b: a capture made before the requirements lost 'mode' is rejected, not silently accepted.
        with self.assertRaisesRegex(g.GateError,'fresh capture required'):
            self.exercise(self.previous(),captured_requirements=REQ|dict(mode='codex-only'))
    def test_closure_without_server_broad_names_next_step(self):
        # T1-4 / D-107 (3): no usable broad (none recorded, or below minimum) names the broad to record.
        empty=self.previous();empty['review']=dict(outcome='pending',broad=None,closure=None)
        short=self.previous();short['review']['broad']['audits']=short['review']['broad']['audits'][:1]
        for old in (None,empty,short):
            with self.subTest(old=old and len((old['review']['broad'] or {}).get('audits',[]))):
                with self.assertRaises(g.GateError) as caught:self.exercise(old,kind='review',source=None)
                self.assertEqual(str(caught.exception),BROAD_REQUIRED)
    def test_changed_plan_requires_new_broad(self):
        old=self.previous();old['review']['broad']['plan_commit']=P.replace('c','f')
        with self.assertRaises(g.GateError):self.exercise(old,kind='review',source=None)
    def test_record_writer_legacy_login_rejected(self):
        # D-150 (1): only the current owner login writes a record; the old login writes nothing.
        with self.assertRaisesRegex(g.GateError,'^record writer must be repository owner$'):self.exercise(self.previous(),login=LEGACY_LOGIN)
        self.assertEqual(self.writes,[])


# MG-D13: synthetic git histories in a tmpdir; the helper's git() is pointed there, never at this clone.
GEN_TRACE='docs/function-design/90-traceability.md';GEN_BIND='src/lib/bindings.ts';DLOG='docs/decision-log.md'
CLASSIFIER=(ROOT/'scripts/ci/classify-changes.sh').read_text()
SEED={'docs/a.md':'a\n','src/app.ts':'app\n',DLOG:'# log\n\nD-1\n',GEN_TRACE:'t1\nt2\nt3\n',GEN_BIND:'b1\n',
      'docs/shared.md':''.join(f'{i}\n' for i in range(1,13)),'public/help.html':'<p>help page body for rename</p>\n',
      'docs/dir/x.md':'x\n','docs/dir/y.md':'y\n','src/x.ts':'export const x = 1\n'}
LANE_EVIDENCE=['https://example.invalid/manual']
# D-154: the line naming the count and the rule; a literal from the packet (Scope「止める文と B の案内」), not from the helper.
RULE_LINE='closure {} 本が見るものと合否: `docs/agent-guidance/merge-evidence.md` の「manualの使い回し」の B'

class Synth:
    """main and a lane branch; `source` is the lane head that passed L3. Syncs merge like the lane does."""
    def __init__(self,tmp):
        self.dir=tmp;self.git('init','-q','-b','main');self.git('config','user.name','test');self.git('config','user.email','test@example.invalid')
        self.base0=self.base=self.commit(SEED,'base');self.git('switch','-qc','lane')
        self.source=self.commit({'docs/lane.md':'lane\n'},'lane work')
    def git(self,*args,check=True):
        return subprocess.run(['git','-C',self.dir,*args],check=check,capture_output=True,text=True).stdout.strip()
    def write(self,files):
        for path,text in files.items():
            target=Path(self.dir,path)
            if text is None:target.unlink()
            else:target.parent.mkdir(parents=True,exist_ok=True);target.write_text(text)
    def commit(self,files,msg='change'):
        self.write(files);self.git('add','-A');self.git('commit','-q','--allow-empty','-m',msg);return self.git('rev-parse','HEAD')
    def main(self,files):
        self.git('switch','-q','main');self.base=self.commit(files,'main');self.git('switch','-q','lane');return self.base
    def sync(self,ref='main',files=None,union=False):
        """Merge ref into the lane; `files` resolves conflicts or edits inside the merge; `union` resolves the decision log."""
        self.git('-c','merge.directoryRenames=false','merge','--no-ff','--no-commit','-q',ref,check=False)
        if union:
            merged=subprocess.run(['git','-C',self.dir,'merge-file','-p','--union','--object-id',f'HEAD:{DLOG}',
                                   self.git('merge-base','HEAD','MERGE_HEAD')+f':{DLOG}',f'MERGE_HEAD:{DLOG}'],
                                  check=True,capture_output=True,text=True).stdout
            self.write({DLOG:merged})
        self.write(files or {});self.git('add','-A');self.git('commit','-q','--no-edit');return self.git('rev-parse','HEAD')
    def move(self,source,target):
        Path(self.dir,target).parent.mkdir(parents=True,exist_ok=True);self.git('mv',source,target)
    def bridge(self,*args,**kw):return g.command(['git','-C',self.dir,*args],**kw)

class SyncCase(unittest.TestCase):
    def setUp(self):
        tmp=tempfile.TemporaryDirectory();self.addCleanup(tmp.cleanup)
        self.repo=Synth(tmp.name)
        self.gate=object.__new__(g.Gate);self.gate.args=args();self.gate.endpoint='repos/'+g.REPO
        self.gate.migration=False  # D-185 (S6): requirements is stubbed here; the lane diff touches no migration
        for target,name,kw in ((g,'git',dict(side_effect=self.repo.bridge)),(self.gate,'contents',dict(return_value=CLASSIFIER))):
            patcher=patch.object(target,name,**kw);patcher.start();self.addCleanup(patcher.stop)
    def head(self):return self.repo.git('rev-parse','HEAD')
    def merges(self,origin=None,head=None,base=None):
        return self.gate.sync_merges(origin or self.repo.source,head or self.head(),base or self.repo.base)
    def refuse(self,*texts,code=1,**kw):
        with self.assertRaises(g.GateError) as caught:self.merges(**kw)
        self.assertEqual(caught.exception.code,code,str(caught.exception))
        for text in texts:self.assertIn(text,str(caught.exception))
        return str(caught.exception)

class SyncOnly(SyncCase):
    """G1..G13: the sync-only condition (packet H2)."""
    def test_sync_only_single_auto_merge(self):
        self.repo.main({'docs/b.md':'b\n'});head=self.repo.sync()
        self.assertEqual([m[0] for m in self.merges()],[head])
    def test_sync_only_uses_directory_renames_false(self):
        # The sync runs with merge.directoryRenames=false; merge-tree must too, or the lane's new file conflicts.
        self.repo.commit({'docs/dir/z.md':'lane file\n'});source=self.head()
        self.repo.main({'docs/dir/x.md':None,'docs/dir/y.md':None,'docs/moved/x.md':'x\n','docs/moved/y.md':'y\n'})
        head=self.repo.sync()
        self.assertEqual([m[0] for m in self.merges(origin=source)],[head])
    def test_sync_only_two_merges(self):
        self.repo.main({'docs/b.md':'b\n'});first=self.repo.sync()
        self.repo.main({'docs/c.md':'c\n'});second=self.repo.sync()
        self.assertEqual([m[0] for m in self.merges()],[first,second])
    def test_sync_only_shared_file_context_shift(self):
        lines=SEED['docs/shared.md'].splitlines(keepends=True)
        self.repo.commit({'docs/shared.md':''.join(lines[:8]+['lane\n']+lines[9:])});source=self.head()
        self.repo.main({'docs/shared.md':'new top\n'+''.join(lines[:3]+['main\n']+lines[4:])})
        head=self.repo.sync()
        self.assertEqual([m[0] for m in self.merges(origin=source)],[head])
    def test_sync_only_generated_conflict_regenerated(self):
        self.repo.commit({GEN_TRACE:'t1\nlane\nt3\n'});source=self.head()
        self.repo.main({GEN_TRACE:'t1\nmain\nt3\n'})
        head=self.repo.sync(files={GEN_TRACE:'t1\nregenerated\nt3\n'})
        self.assertEqual([m[0] for m in self.merges(origin=source)],[head])
    def test_sync_only_generated_regen_commit(self):
        self.repo.main({'docs/b.md':'b\n'});merge=self.repo.sync()
        head=self.repo.commit({GEN_BIND:'b2\n'},'regenerate')
        self.assertEqual([m[0] for m in self.merges()],[merge])
        self.assertNotEqual(head,merge)
    def test_sync_only_rejects_lane_commit(self):
        self.repo.main({'docs/b.md':'b\n'});self.repo.sync()
        lane=self.repo.commit({'docs/lane.md':'more\n',GEN_BIND:'b2\n'})
        self.refuse('lane commit '+lane,'docs/lane.md')
    def test_sync_only_rejects_manual_conflict_resolution(self):
        self.repo.commit({'docs/a.md':'lane\n'});source=self.head()
        self.repo.main({'docs/a.md':'main\n'})
        head=self.repo.sync(files={'docs/a.md':'by hand\n'})
        self.refuse('merge '+head,'docs/a.md',origin=source)
    def test_sync_only_rejects_edit_inside_merge(self):
        self.repo.main({'docs/b.md':'b\n'})
        head=self.repo.sync(files={'docs/lane.md':'edited inside the merge\n'})
        self.refuse('merge '+head,'docs/lane.md')
    def test_sync_only_rejects_non_main_second_parent(self):
        # A side branch merged mid-list, then a normal last sync: only the ancestor check catches the side merge.
        self.repo.git('branch','side',self.repo.base0);self.repo.git('switch','-q','side')
        side=self.repo.commit({'docs/side.md':'side\n'});self.repo.git('switch','-q','lane')
        bad=self.repo.sync('side')
        self.repo.main({'docs/b.md':'b\n'});self.repo.sync()
        self.refuse('merge '+bad,side,'not in main')
        # Judgment impossible (unknown base object) is exit 2, never satisfied, and names git fetch origin.
        with self.assertRaises(g.GateError) as caught:self.gate.reusable(self.repo.source,self.head(),'f'*40)
        self.assertEqual(caught.exception.code,2);self.assertIn('git fetch origin',str(caught.exception))
    def test_sync_only_rejects_stale_last_parent(self):
        self.repo.main({'docs/b.md':'b\n'});merge=self.repo.sync()
        stale=self.repo.base;self.repo.main({'docs/c.md':'c\n'})
        self.refuse('last sync merge '+merge,stale)
        self.repo.commit({GEN_BIND:'b2\n'},'regenerate')
        self.refuse('last sync merge '+merge,stale)
    def test_sync_only_rejects_ambiguous_merge_base(self):
        # Criss-cross: the lane merges main's M1 while main merges the lane's L1.
        l1=self.repo.source;self.repo.main({'docs/m1.md':'m1\n'});origin=self.repo.sync()
        self.repo.git('switch','-q','main');self.repo.git('merge','--no-ff','-q','-m','main takes lane',l1);self.repo.base=self.head()
        self.repo.git('switch','-q','lane');self.repo.main({'docs/m2.md':'m2\n'});head=self.repo.sync()
        self.refuse('merge '+head,'ambiguous merge-base',origin=origin)
    def test_sync_only_generated_exception_is_exact(self):
        self.repo.main({'docs/b.md':'b\n'});self.repo.sync()
        for path in (GEN_TRACE+'.bak','src/lib/bindings.tsx'):
            with self.subTest(path=path):
                lane=self.repo.commit({path:'near miss\n'})
                self.refuse('lane commit '+lane,path)
                self.repo.git('reset','-q','--hard','HEAD~1')
        # A normal path renamed into a generated path is a deletion of the normal path (1-parent and in-merge).
        self.repo.git('reset','-q','--hard',self.repo.source);source=self.repo.commit({GEN_TRACE:None})
        self.repo.main({'docs/c.md':'c\n'});self.repo.sync()
        self.repo.move('public/help.html',GEN_TRACE);self.repo.git('commit','-qm','rename');lane=self.head()
        self.refuse('lane commit '+lane,'public/help.html',origin=source)
        self.repo.git('reset','-q','--hard','HEAD~1');self.repo.main({'docs/d.md':'d\n'})
        self.repo.git('-c','merge.directoryRenames=false','merge','--no-ff','--no-commit','-q','main')
        self.repo.move('public/help.html',GEN_TRACE);self.repo.git('commit','-q','--no-edit');head=self.head()
        self.refuse('merge '+head,'public/help.html',origin=source)
    def test_sync_only_decision_log_union_conflict(self):
        self.repo.commit({DLOG:SEED[DLOG]+'\nD-2 lane\n'});source=self.head()
        self.repo.main({DLOG:SEED[DLOG]+'\nD-3 main\n'})
        head=self.repo.sync(union=True)
        self.assertEqual([m[0] for m in self.merges(origin=source)],[head])
        self.assertIn('D-2 lane',self.repo.git('show',f'{head}:{DLOG}'))
        for text in (SEED[DLOG]+'\nD-3 main\n',SEED[DLOG]+'\nD-3 main\n\nD-2 lane\n'):
            with self.subTest(text=text):
                self.repo.git('reset','-q','--hard',source)
                bad=self.repo.sync(files={DLOG:text})
                self.refuse('merge '+bad,DLOG,origin=source)

class CodeFree(SyncCase):
    """C1..C5: the code-free condition (packet H3) over the main side of each sync merge."""
    def code(self,files):
        self.repo.main(files);self.repo.sync();return self.gate.code_paths(self.merges(),self.repo.base)
    def test_code_free_docs_only(self):
        self.assertEqual(self.code({'docs/b.md':'b\n','docs/plans/2026-01-01-x.md':'p\n',GEN_TRACE:'t1\nt2\nt3\nt4\n'}),[])
    def test_code_free_rejects_rust(self):
        self.assertEqual(self.code({'docs/b.md':'b\n','src-tauri/src/x.rs':'fn x() {}\n'}),['src-tauri/src/x.rs'])
    def test_code_free_rejects_frontend_and_generated_binding(self):
        self.assertEqual(self.code({'docs/b.md':'b\n',GEN_BIND:'b2\n','package.json':'{}\n'}),['package.json',GEN_BIND])
    def test_code_free_rejects_unknown_and_control(self):
        self.assertEqual(self.code({'weird/x.bin':'?\n'}),['weird/x.bin'])
        # The second sync adds a control path; the union over both merges names both.
        self.assertEqual(self.code({'scripts/pr-gate.py':'#\n','docs/c.md':'c\n'}),['scripts/pr-gate.py','weird/x.bin'])
    def test_path_must_read_as_one_line_on_reuse(self):
        # AC5 (D-186 S2): the sync reuse route classifies main-side paths too; a path that is not one line is a verdict
        # (exit 1) naming the fix, never wrapped as `reuse undecidable`.
        self.repo.main({'docs/a\nb.md':'x\n'});self.repo.sync()
        for hands in (False,True):
            with self.subTest(hands=hands),self.assertRaises(g.GateError) as caught:
                self.gate.reusable(self.repo.source,self.head(),self.repo.base,hands=hands)
            self.assertEqual(caught.exception.code,1)
            self.assertIn("1 行として読めない path 'docs/a\\nb.md'。path の名を 1 行で読める名に直す",str(caught.exception))
            self.assertNotIn('reuse undecidable',str(caught.exception))
    def test_path_names_keep_cr_and_lf_on_reuse(self):
        # AC5 (D-186 S2, Final round 1): Git's NUL-separated paths are decoded byte by byte, so CR and LF name two paths
        # in the stop, from the main side (changed) and from a hand-resolved conflict (merge-tree).
        self.repo.main({'docs/a\rb.md':'x\n','docs/a\nb.md':'y\n'});self.repo.sync()
        with self.assertRaises(g.GateError) as caught:self.gate.reusable(self.repo.source,self.head(),self.repo.base)
        self.assertIn("1 行として読めない path 'docs/a\\nb.md', 'docs/a\\rb.md'。",str(caught.exception))
    def test_hand_resolved_cr_path_named_on_reuse(self):
        self.repo.source=self.repo.commit({'docs/c\rd.md':'lane\n'});self.repo.main({'docs/c\rd.md':'main\n'})
        self.repo.sync(files={'docs/c\rd.md':'both\n'})
        with self.assertRaises(g.GateError) as caught:self.gate.reusable(self.repo.source,self.head(),self.repo.base,hands=True)
        self.assertIn("1 行として読めない path 'docs/c\\rd.md'。",str(caught.exception))
    def test_code_free_rename_both_sides(self):
        self.repo.git('switch','-q','main');self.repo.move('src/x.ts','docs/x.md');self.repo.git('commit','-qm','move')
        self.repo.base=self.head();self.repo.git('switch','-q','lane');self.repo.sync()
        self.assertIn('src/x.ts',self.gate.code_paths(self.merges(),self.repo.base))

NO_MANUAL=REQ|dict(manual=False,r4=False)
LOW=dict(risk='R0',plan_commit=None,amendments=[],minimum=0,manual=True,r4=False)
SYNC=dict(pass_model=None,run_ref=None,values=[],reviewed_head=None,pr_reviews=None)

class SyncRecords(SyncCase):
    """R1..R13, S2..S7, V5..V6, G5, C6: record and status against a synthetic repo."""
    exercise=RecordLifecycle.exercise
    carried=dict(outcome='pass',evidence=LANE_EVIDENCE)
    def old(self,head=None,base=None,req=REQ,manual='pass',**manual_extra):
        record=good_record();record['head']=head or self.repo.source;record['base']=base or self.repo.base0
        if req['minimum']:record['review']['broad'].update(head=record['head'],base=record['base'])
        else:record['review']=dict(outcome='not-required',broad=None,closure=None)
        record['manual']=dict(outcome=manual,evidence=list(LANE_EVIDENCE))|manual_extra
        if not req['r4']:record['r4']=dict(outcome='not-required',evidence=[])
        return record
    def rec(self,old,kind='r4',req=REQ,source=None,**kw):
        return self.exercise(old,kind=kind,source=source,head=self.head(),base=self.repo.base,req=req,real=True,**kw)
    def stop(self,old,*texts,**kw):
        with self.assertRaises(g.GateError) as caught:self.rec(old,**kw)
        self.assertEqual(self.writes,[])
        for text in texts:self.assertIn(text,str(caught.exception))
        return str(caught.exception)
    def sync_review(self,old,**kw):return self.rec(old,kind='review',req=NO_MANUAL,stage='sync',**SYNC|kw)
    def sync_stop(self,old,*texts):return self.stop(old,*texts,kind='review',req=NO_MANUAL,stage='sync',**SYNC)
    def docs_sync(self,name='b'):self.repo.main({f'docs/{name}.md':name+'\n'});return self.repo.sync()
    def code_sync(self):self.repo.main({'src/app.ts':'app2\n'});return self.repo.sync()
    def status(self,record,req):
        # Status reads git and the classifier only: a GitHub call here would be a write path.
        with patch.object(g,'api',side_effect=AssertionError('status must not call GitHub here')):
            self.gate.nonci(dict(head=self.head(),base=self.repo.base,requirements=req,server=dict(record=record)))

    def test_auto_carry_on_sync_record(self):
        self.docs_sync()
        for kind in ('r4','review'):
            with self.subTest(kind=kind):
                record=self.rec(self.old(),kind=kind)
                self.assertEqual(record['manual'],self.carried|dict(source_head=self.repo.source))
        for outcome in ('pending','fail'):
            with self.subTest(outcome=outcome):
                self.assertEqual(self.rec(self.old(manual=outcome))['manual'],dict(outcome='pending',evidence=[]))
    def test_auto_carry_keeps_source_and_evidence(self):
        self.docs_sync()
        old=self.old(source_head=self.repo.base0,reuse_approval=APPROVAL)
        old['manual']['evidence']=['https://example.invalid/l3-a','https://example.invalid/l3-b']
        self.assertEqual(self.rec(old)['manual'],old['manual'])
        old=self.old()
        self.assertEqual(self.rec(old)['manual']['source_head'],old['head'])
    def test_code_sync_stops_non_manual_record(self):
        self.code_sync()
        message=self.stop(self.old(),'src/app.ts','--outcome pass --evidence '+LANE_EVIDENCE[0],
                          '--reuse-from '+self.repo.source+' --reuse-approval POINTER','--outcome pending',kind='review')
        self.assertIn('owner',message)
        # Nothing was written, so B still works on the same server record.
        self.assertEqual(self.rec(self.old(),kind='manual',source=self.repo.source,approval=APPROVAL)['manual']['reuse_approval'],APPROVAL)
    def test_lane_commit_stops_with_reason(self):
        # D-154 (TD-724 / TD-711): a lane commit inside the set no longer leaves redo L3 as the only step. The record
        # still stops before any write and now names B. A lane commit outside the set stays redo-only.
        self.docs_sync();self.repo.commit({'docs/lane.md':'more\n'})
        self.stop(self.old(),'manual pass not carried','lane の commit の path: docs/lane.md',
                  '--reuse-from '+self.repo.source+' --reuse-approval POINTER','--outcome pending',RULE_LINE.format(1))
        self.repo.git('reset','-q','--hard','HEAD~1');lane=self.repo.commit({'src/app.ts':'more\n'})
        with patch.object(self.gate,'code_paths',wraps=self.gate.code_paths) as spy:
            message=self.stop(self.old(),'lane commit '+lane,'集合の外','src/app.ts','--outcome pending')
        spy.assert_not_called()
        self.assertNotIn('--reuse-approval',message)
    def test_b_reuse_with_approval(self):
        self.code_sync()
        record=self.rec(self.old(),kind='manual',source=self.repo.source,approval=APPROVAL)
        self.assertEqual(record['manual'],self.carried|dict(source_head=self.repo.source,reuse_approval=APPROVAL))
        with self.assertRaises(g.GateError) as caught:self.rec(self.old(),kind='manual',reuse_approval=APPROVAL)
        self.assertEqual(caught.exception.code,2)
    def test_auto_carry_chain(self):
        self.docs_sync();first=self.rec(self.old())
        self.docs_sync('c');second=self.rec(first)
        self.assertEqual(second['manual'],self.carried|dict(source_head=self.repo.source))
    def test_b_then_docs_sync_keeps_approval(self):
        self.code_sync();b=self.rec(self.old(),kind='manual',source=self.repo.source,approval=APPROVAL)
        self.docs_sync()
        self.assertEqual(self.rec(b)['manual'],self.carried|dict(source_head=self.repo.source,reuse_approval=APPROVAL))
    def test_b_source_must_match_original(self):
        first_head=self.docs_sync();first=self.rec(self.old())
        self.code_sync()
        with self.assertRaisesRegex(g.GateError,'manual source/evidence mismatch'):
            self.rec(first,kind='manual',source=first_head,approval=APPROVAL)
        self.assertEqual(self.writes,[])
        self.assertEqual(self.rec(first,kind='manual',source=self.repo.source,approval=APPROVAL)['manual']['source_head'],self.repo.source)
    def test_explicit_a_requires_code_free(self):
        coded=self.code_sync()
        with self.assertRaisesRegex(g.GateError,'src/app.ts'):self.rec(self.old(),kind='manual',source=self.repo.source,approval=None)
        self.assertEqual(self.writes,[])
        self.docs_sync()
        record=self.rec(self.old(head=coded,base=self.repo.base0),kind='manual',source=coded,approval=None)
        self.assertEqual(record['manual'],self.carried|dict(source_head=coded))
    def test_r4_never_carried(self):
        self.docs_sync()
        self.assertEqual(self.rec(self.old(),kind='review')['r4'],dict(outcome='pending',evidence=[]))
    def test_b_then_explicit_a_keeps_approval(self):
        self.code_sync();b=self.rec(self.old(req=LOW),kind='manual',req=LOW,source=self.repo.source,approval=APPROVAL)
        self.docs_sync()
        a=self.rec(b,kind='manual',req=LOW,source=self.repo.source,approval=None)
        self.assertEqual(a['manual'],self.carried|dict(source_head=self.repo.source,reuse_approval=APPROVAL))
        self.status(a,LOW)
    def test_base_only_change_stops_non_manual_record(self):
        self.repo.main({'docs/b.md':'b\n'})
        for kind in ('r4','review'):
            with self.subTest(kind=kind):self.stop(self.old(),'base が進んだ。先に同期する','merge origin/main',kind=kind)
    def test_manual_without_reuse_skips_reuse_check(self):
        self.docs_sync()
        for outcome,values in (('pending',['https://example.invalid/redo']),('pass',['https://example.invalid/new-l3'])):
            with self.subTest(outcome=outcome):
                record=self.rec(self.old(head=OLD),kind='manual',outcome=outcome,values=values)
                self.assertEqual(record['manual'],dict(outcome=outcome,evidence=values))
    def test_sync_only_generated_regen_commit(self):
        # G5: the head is a 1-parent regeneration after the merge; record carries the manual and status passes.
        self.docs_sync();self.repo.commit({GEN_BIND:'b2\n'},'regenerate')
        record=self.rec(self.old(),kind='r4')
        self.assertEqual(record['manual'],self.carried|dict(source_head=self.repo.source))
        low=self.rec(self.old(req=LOW),req=LOW,kind='manual',source=self.repo.source,approval=None)
        self.status(low,LOW)
    def test_code_free_union_over_sync_merges(self):
        # C6: main changes code, the lane syncs, main reverts it; the union over every merge still names the code.
        self.code_sync();self.repo.main({'src/app.ts':'app\n','docs/b.md':'b\n'});self.repo.sync()
        self.stop(self.old(),'src/app.ts')
        self.sync_stop(self.old(req=NO_MANUAL),'src/app.ts')
    def test_sync_stage_rejects_code_sync(self):
        self.code_sync()
        self.sync_stop(self.old(req=NO_MANUAL),'src/app.ts','監査の closure を要る')
    def test_sync_stage_needs_passed_review(self):
        self.docs_sync()
        for outcome in ('pending','fail'):
            old=self.old(req=NO_MANUAL);old['review']['outcome']=outcome
            with self.subTest(outcome=outcome):self.sync_stop(old,'監査の closure を要る')
        self.sync_stop(None,'監査の closure を要る')
    def test_sync_stage_needs_changed_head(self):
        old=self.old(req=NO_MANUAL)
        self.sync_stop(old,'新しい head での最初の record')
        self.docs_sync();first=self.rec(old,req=NO_MANUAL,kind='r4',outcome='not-required',values=[])
        self.assertEqual(first['review']['outcome'],'pending')
        self.sync_stop(first,'新しい head での最初の record')
    def test_sync_stage_requires_same_plan_contract(self):
        self.docs_sync();old=self.old(req=NO_MANUAL);old['review']['broad']['amendments']=[OLD]
        self.sync_stop(old,FRESH_BROAD)
    def test_review_kind_names_no_review_for_r0r1(self):
        # MG-D13 / D-127: R0/R1 has no review record; every stage stops on that reason, before any write.
        stages=dict(sync=SYNC,docs=SYNC|dict(values=['https://example.invalid/p3']),broad={},closure={})
        for sync in ('docs_sync','code_sync'):
            getattr(self,sync)()
            for stage,kw in stages.items():
                with self.subTest(sync=sync,stage=stage):
                    with self.assertRaises(g.GateError) as caught:self.rec(self.old(req=LOW),kind='review',req=LOW,stage=stage,**kw)
                    self.assertEqual(caught.exception.code,2)
                    self.assertEqual(self.writes,[])
                    message=str(caught.exception)
                    self.assertIn('R0/R1',message)
                    for wrong in ('takes only','manual pass not carried'):self.assertNotIn(wrong,message)
    def test_sync_stage_carries_manual_and_closure(self):
        # MG-D13 A + sync closure: one --review-stage sync record carries the manual and records the machine closure.
        self.docs_sync()
        old=self.old()
        record=self.rec(old,kind='review',stage='sync',**SYNC)
        self.assertEqual(record['repo'],g.REPO)
        self.assertEqual(record['review']['broad'],old['review']['broad'])
        self.assertEqual(record['manual'],self.carried|dict(source_head=self.repo.source))
        self.assertEqual(record['review']['closure'],dict(head=self.head(),base=self.repo.base,sync_from=self.repo.source))
        self.assertEqual(record['review']['outcome'],'pass')
        self.assertEqual(record['r4'],dict(outcome='pending',evidence=[]))
    def test_origin_legacy_url_rejected(self):
        # D-150 (1): an origin still at the old name is refused in every accepted URL form.
        self.repo.git('remote','add','origin','https://github.com/'+g.REPO)
        g.Gate(args())
        for url in (f'git@github.com:{LEGACY}.git',f'git@github.com:{LEGACY}',f'https://github.com/{LEGACY}.git',f'https://github.com/{LEGACY}'):
            self.repo.git('remote','set-url','origin',url)
            with self.subTest(url=url),self.assertRaisesRegex(g.GateError,'^origin repo mismatch$'):g.Gate(args())
    def test_sync_stage_chain_keeps_audited_origin(self):
        self.docs_sync();first=self.sync_review(self.old(req=NO_MANUAL))
        self.assertEqual(first['review']['closure'],dict(head=self.head(),base=self.repo.base,sync_from=self.repo.source))
        self.docs_sync('c');second=self.sync_review(first)
        self.assertEqual(second['review']['closure'],dict(head=self.head(),base=self.repo.base,sync_from=self.repo.source))
        self.assertEqual(second['review']['broad'],first['review']['broad'])
        audited=self.head();old=copy.deepcopy(second)
        old['review']['closure']=dict(head=audited,base=self.repo.base,audit=dict(model='opus',run_ref='closure',evidence=['https://example.invalid/c']))
        self.docs_sync('d')
        self.assertEqual(self.sync_review(old)['review']['closure']['sync_from'],audited)
    def test_nonci_rechecks_manual_chain(self):
        self.docs_sync()
        record=self.old(head=self.head(),base=self.repo.base,req=LOW,source_head=self.repo.source)
        self.status(record,LOW)
        # D-154: status still refuses a lane commit after a manual without reuse_approval; the reason is now the
        # missing approval for the named path. A lane commit outside the set is refused with or without one.
        lane=self.repo.commit({'docs/lane.md':'after\n'});record['head']=lane
        with self.assertRaisesRegex(g.GateError,'lane changes without approval: docs/lane.md$'):self.status(record,LOW)
        outside=self.repo.commit({'src/app.ts':'after\n'});record['head']=outside
        for manual in (record['manual'],record['manual']|dict(reuse_approval=APPROVAL)):
            with self.subTest(manual=sorted(manual)),self.assertRaisesRegex(g.GateError,'lane commit '+outside+'.*集合の外.*src/app.ts'):
                self.status(record|dict(manual=manual),LOW)
    def test_nonci_rechecks_sync_closure(self):
        def closure_record():
            record=self.old(head=self.head(),base=self.repo.base,req=NO_MANUAL)
            record['manual']=dict(outcome='not-required',evidence=[])
            record['review']['broad'].update(head=self.repo.source,base=self.repo.base0)
            record['review']['closure']=dict(head=self.head(),base=self.repo.base,sync_from=self.repo.source)
            return record
        self.docs_sync();self.status(closure_record(),NO_MANUAL)
        self.code_sync()
        with self.assertRaisesRegex(g.GateError,'src/app.ts'):self.status(closure_record(),NO_MANUAL)

# The fake gh executes as a process and validates HTTP endpoint/argv wiring, not just a mocked verdict.
FAKE_GH=r'''#!/usr/bin/env python3
import json,os,sys
from pathlib import Path
state_path=Path(os.environ['PR_GATE_FIXTURE'])
s=json.loads(state_path.read_text());a=sys.argv[1:]
s['calls'].append(a)
def save():state_path.write_text(json.dumps(s))
save()
if s.get('offline'):sys.exit(9)
if a[0]=='pr':
    assert a[1] in ('ready','merge') and '--repo' in a and '--admin' not in a
    if a[1]=='merge':
        assert a[a.index('--match-head-commit')+1]==s['pr']['head']['sha']
        if s.get('merge_race'):sys.exit(1)
        s['pr']['merged']=True
    else:s['pr']['draft']=False
    save();sys.exit(0)
assert a[0]=='api' and a[1:3]==['--hostname','github.com']
method=a[a.index('-X')+1];path=a[7]
if s.get('http_error_path') and s['http_error_path'] in path:sys.exit(1)
if method!='GET':
    assert '/issues/' in path and '/comments' in path
    payload=json.load(sys.stdin);assert list(payload)==['body']
    s['comments']=[dict(id=1,user=dict(login=s['owner']),body=payload['body'],updated_at='now')]
    save();print(json.dumps(s['comments'][0]));sys.exit(0)
if path=='user':value={'login':s['owner']}
elif '/pulls/7/files' in path:value=s['file_pages'] if 'file_pages' in s else [s['files']]
elif '/pulls/7/reviews' in path:value=s['review_pages'] if 'review_pages' in s else [s.get('reviews',[])]
elif path.endswith('/pulls/7'):
    s['reads']=s.get('reads',0)+1
    if s.get('head_race_at')==s['reads']:s['pr']['head']['sha']='e'*40
    save();value=s['pr']
elif '/issues/7/comments' in path:value=[s['comments']]
elif '/contents/' in path:
    import base64
    name=path.split('/contents/')[1].split('?')[0]
    # Head listings stay served so a regression back to listing-based selection is caught.
    if name=='docs':value=[dict(type='dir',name='plans',path='docs/plans')]
    elif name=='docs/plans':value=s.get('packets',[])
    else:
        ref=path.split('?ref=')[1]
        # D-185: `shape` serves a malformed answer as is, `raw` a base64 text as is.
        if name in s.get('shape',{}):value=s['shape'][name]
        elif name in s.get('raw',{}):value={'encoding':'base64','content':s['raw'][name]}
        else:
            content=s.get('snapshots',{}).get(ref,{}).get(name,s['contents'][name])
            value={'encoding':'base64','content':base64.b64encode(content.encode()).decode()}
elif '/git/trees/' in path:
    assert path.endswith('?recursive=1') and path.split('/git/trees/')[1].split('?')[0]==s['pr']['head']['sha']
    # D-185: the head tree (path, mode, truncated); by default every file the PR or the contents name, as regular files.
    names=sorted({f['filename'] for f in s.get('files',[]) if f['status']!='removed'}|set(s['contents']))
    value=s['tree'] if 'tree' in s else dict(truncated=False,tree=[dict(path=n,mode='100644',type='blob') for n in names])
elif '/rules/branches/main' in path:value=[s['effective']]
elif '/rulesets/1' in path:value=s['policy']
elif '/actions/workflows/ci.yml/runs' in path:value=[{'workflow_runs':s['runs']}]
elif '/check-suites/2/check-runs' in path:value=[{'check_runs':s['checks']}]
else:raise AssertionError(path)
print(json.dumps(value))
'''

HELPER='scripts/pr-gate.py';HELPER_TEXT=(ROOT/HELPER).read_text()

class CLI(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory();self.root=Path(self.tmp.name)
        self.repo=self.root/'repo';self.repo.mkdir();self.bin=self.root/'bin';self.bin.mkdir()
        self.gh=self.bin/'gh';self.gh.write_text(FAKE_GH);self.gh.chmod(0o755)
        def git(*args):return subprocess.check_output(['git','-C',str(self.repo),*args],text=True).strip()
        self.git=git;git('init','-q','-b','feature');git('config','user.name','test');git('config','user.email','test@example.invalid')
        (self.repo/'.gitignore').write_text('.local/\n');git('add','.');git('commit','-qm','fixture');self.head=git('rev-parse','HEAD')
        git('remote','add','origin','https://github.com/'+g.REPO+'.git')
        policy=json.loads((ROOT/'.github/merge-gate-ruleset.json').read_text())
        self.state={'owner':g.OWNER,'calls':[],'pr':dict(number=7,state='open',merged=False,draft=True,
            head=dict(sha=self.head,ref='feature',repo=dict(full_name=g.REPO)),base=dict(sha=self.head,ref='main',repo=dict(full_name=g.REPO)),mergeable=True,mergeable_state='clean',
            body='## 要約\n\nRisk: R0（目視: 不要）\n'),
            'files':[dict(filename='docs/example.md',status='modified')], 'comments':[], 'policy':policy,
            'contents':{'scripts/ci/classify-changes.sh':(ROOT/'scripts/ci/classify-changes.sh').read_text(),g.POLICY:json.dumps(policy),
                        HELPER:HELPER_TEXT},
            'effective':[r|{'ruleset_id':1} for r in policy['rules']],
            'runs':[dict(id=10,head_sha=self.head,created_at='2026-09-14',event='pull_request',path='.github/workflows/ci.yml',head_repository=dict(full_name=g.REPO),head_branch='feature',status='completed',conclusion='success',check_suite_id=2,html_url='https://example.invalid/run')],
            'checks':[dict(name='Merge gate',app=dict(id=15368),status='completed',conclusion='success')]}
        self.file=self.root/'api.json';self.save()
    def tearDown(self):self.tmp.cleanup()
    def save(self):self.file.write_text(json.dumps(self.state))
    def load(self):self.state=json.loads(self.file.read_text());return self.state
    def run_cli(self,action,*extra,expected=0):
        before=self.git('status','--porcelain')
        value=subprocess.run(['python3',str(ROOT/'scripts/pr-gate.py'),action,'--pr','7','--risk','R0','--manual','not-required','--json',*extra],cwd=self.repo,
            env={**os.environ,'PATH':str(self.bin)+os.pathsep+os.environ['PATH'],'PR_GATE_FIXTURE':str(self.file)},capture_output=True,text=True)
        self.assertEqual(value.returncode,expected,value.stdout+value.stderr)
        self.assertEqual(self.git('status','--porcelain'),before)
        return json.loads(value.stdout) if value.returncode==0 else value.stderr
    @staticmethod
    def packet_text(fields):
        return '## Workflow State\n'+''.join(f'- {k}: {v}\n' for k,v in fields.items())+'\n## Risk\nRisk: '+fields['Risk']+'\n'

    def configure_packet(self, **overrides):
        packet='docs/plans/2026-09-14-fixture.md'
        # D-145 (4): the helper reads the packet's form from the commit that added it after the base.
        path=self.repo/packet;path.parent.mkdir(parents=True,exist_ok=True)
        path.write_text(self.packet_text({'Phase':'plan-gate','Risk':'R3','Plan Commit':'pending','Amendments':'none'}))
        self.git('add',packet);self.git('commit','--allow-empty','-qm','plan-first')
        self.plan_ref=self.git('rev-parse','HEAD')
        self.git('commit','--allow-empty','-qm','candidate after plan')
        self.head=self.git('rev-parse','HEAD')
        self.state['pr']['head']['sha']=self.head
        self.state['runs'][0]['head_sha']=self.head
        self.state['files']=self.state['files']+[dict(filename=packet,status='added')]
        fields={'Phase':'implementing','Risk':'R3',
                'Plan Commit':self.plan_ref,'Amendments':'none','Coordinator':'owner','Writer':'codex','Plan Reviewer':'opus',
                'Final Reviewer':'sonnet+opus','Final Review Minimum':'2','Human Gate':'ready,merge'} | overrides
        self.state['contents'][packet]=self.packet_text(fields)
        # Approval snapshot predates its own SHA; phase/self-reference are not gate conditions.
        approved=fields | {'Phase':'plan-gate','Plan Commit':'pending'}
        self.state['snapshots']={self.plan_ref:{packet:self.packet_text(approved)}}
        self.save()
        return packet,fields

    def test_unamended_gate_condition_changes_are_rejected(self):
        cases=[({'Risk':'R4','Human Gate':'ready,merge,manual,r4'},'Risk','R3'),
               ({'Human Gate':'ready,merge,manual'},'Human Gate','ready,merge'),
               ({},'Final Review Minimum','1')]
        for approved,key,value in cases:
            with self.subTest(field=key):
                packet,fields=self.configure_packet(**approved)
                self.state['contents'][packet]=self.packet_text(fields | {key:value})
                self.save()
                result=self.run_cli('status','--packet',packet,expected=1)
                self.assertIn('approved packet condition changed: '+key,result)
                self.run_cli('ready','--packet',packet,expected=1)

    def test_plan_change_after_approval_rejected(self):
        # Final review C1 (D-145 H2/H7): the plan sections of the latest approved snapshot bind HEAD; a Scope edit
        # without a Gated Amendment stops status, capture and Ready, and names the --amend route.
        packet,fields=self.configure_packet()
        scope=lambda text:text+'\n## Scope\n\n- reviewed item\n'
        self.state['snapshots'][self.plan_ref][packet]=scope(self.state['snapshots'][self.plan_ref][packet])
        self.state['contents'][packet]=scope(self.packet_text(fields));self.save()
        self.assertNotIn('approved plan changed',' '.join(self.run_cli('status','--packet',packet)['blockers']))
        self.state['contents'][packet]=self.packet_text(fields)+'\n## Scope\n\n- reviewed item\n- unreviewed item\n';self.save()
        for action in ('status','capture','ready'):
            with self.subTest(action=action):
                error=self.run_cli(action,'--packet',packet,expected=1)
                for text in ('approved plan changed','Scope','plan-approve.sh '+packet+' --amend'):self.assertIn(text,error)
    def test_old_pre_gate_phase_is_not_approved(self):
        # Final review C1: an old packet still at a pre-gate Phase is not approved even with a SHA (the old rule).
        packet,fields=self.configure_packet(Phase='plan-gate')
        status=self.run_cli('status','--packet',packet)
        self.assertEqual(status['blockers'],['Plan Gate incomplete'])
        self.assertIn('Plan Gate incomplete',self.run_cli('capture','--packet',packet,expected=1))
    def test_execution_mode_change_is_not_a_gate_condition(self):
        # T-H6: approved snapshot carries Execution Mode; current changes or drops it without a condition error.
        for current in ('dual-vendor-no-fable',None):
            with self.subTest(current=current):
                packet,fields=self.configure_packet(**{'Execution Mode':'fable-window'})
                if current is None:
                    fields=dict(fields);del fields['Execution Mode']
                else:
                    fields=fields|{'Execution Mode':current}
                self.state['contents'][packet]=self.packet_text(fields);self.save()
                status=self.run_cli('status','--packet',packet)
                self.assertEqual(status['state'],'Draft')
                self.assertFalse([b for b in status['blockers'] if 'approved packet condition changed' in b],status['blockers'])

    def test_registered_amendment_order_cannot_roll_back_manual(self):
        packet='docs/plans/2026-09-14-fixture.md'
        path=self.repo/packet;path.parent.mkdir(parents=True)
        fields={'Phase':'plan-gate','Risk':'R3',
                'Plan Commit':'pending','Amendments':'none','Coordinator':'owner','Writer':'codex','Plan Reviewer':'opus',
                'Final Reviewer':'sonnet','Final Review Minimum':'1','Human Gate':'ready,merge,manual'}
        def commit(subject):
            path.write_text(self.packet_text(fields));self.git('add',packet);self.git('commit','-qm',subject)
            return self.git('rev-parse','HEAD')
        plan=commit('plan-first')
        fields.update({'Phase':'implementing','Plan Commit':plan})
        commit('approve plan')
        fields['Human Gate']='ready,merge'
        a1=commit('A1 approved without manual')
        fields['Amendments']=a1;commit('register A1')
        fields['Human Gate']='ready,merge,manual'
        a2=commit('A2 requires manual')
        fields['Amendments']=a1+', '+a2
        commit('register A2')
        self.state['files']=[dict(filename=packet,status='added')]
        self.state['snapshots']={ref:{packet:self.git('show',ref+':'+packet)} for ref in (plan,a1,a2)}
        def observe():
            self.state['pr']['head']['sha']=self.git('rev-parse','HEAD')
            self.state['contents'][packet]=path.read_text();self.save()
            capture=self.run_cli('capture','--packet',packet)['capture']
            # D-145 (5): the checker measures active packets from the fixture's base commit.
            check=subprocess.run(['bash',str(ROOT/'scripts/check-workflow-git.sh')],cwd=self.repo,capture_output=True,text=True,
                                 env={**os.environ,'WORKFLOW_BASE_SHA':self.state['pr']['base']['sha']})
            return json.loads(Path(capture).read_text())['requirements'],check
        required,check=observe()
        self.assertTrue(required['manual'])
        self.assertEqual(check.returncode,0,check.stdout+check.stderr)
        fields.update({'Amendments':a2+', '+a1,'Human Gate':'ready,merge'})
        commit('invalid reorder restores older A1 conditions')
        downgraded,check=observe()
        # The helper selects the last entry; shared PK5 must make this candidate unmergeable.
        self.assertFalse(downgraded['manual'])
        self.assertNotEqual(check.returncode,0,'PK5 accepted A2,A1 and helper captured manual=false: '+check.stdout)
        self.assertIn('Amendments が削除・変更されています',check.stdout)

    def test_latest_amendment_snapshot_owns_gate_conditions(self):
        packet,fields=self.configure_packet(**{'Human Gate':'ready,merge,manual'})
        amended=fields | {'Final Review Minimum':'1','Human Gate':'ready,merge'}
        self.state['snapshots'][P]={packet:self.packet_text(amended | {'Phase':'plan-gate','Plan Commit':'pending'})}
        self.state['contents'][packet]=self.packet_text(amended | {'Amendments':P})
        self.save()
        self.assertEqual(self.run_cli('status','--packet',packet)['state'],'Draft')
        # Merely pointing to the old Plan Commit cannot authorize the amendment's conditions.
        self.state['contents'][packet]=self.packet_text(amended)
        self.save()
        self.assertIn('approved packet condition changed',self.run_cli('status','--packet',packet,expected=1))

    def test_status_capture_ready_merge(self):
        self.assertEqual(self.run_cli('status')['blockers'],[])
        self.assertTrue(all(c[0]=='api' and 'GET' in c for c in self.load()['calls']))
        capture=self.run_cli('capture')['capture'];self.assertTrue(Path(capture).is_file())
        self.run_cli('ready');self.run_cli('merge')
        self.assertTrue(self.load()['pr']['merged'])
    def test_packet_double_audit_cli(self):
        packet,fields=self.configure_packet()
        self.state['files']=[dict(filename='scripts/pr-gate.py',status='modified'),dict(filename=packet,status='added')];self.save()
        common=('--packet',packet)
        capture=self.run_cli('capture',*common)['capture']
        self.run_cli('record',*common,'--capture',capture,'--kind','review','--review-stage','broad','--pass-model','sonnet','--run-ref','sonnet-audit','--evidence','https://example.invalid/sonnet','--outcome','pending','--reviewed-head',self.head,'--pr-reviews','0')
        self.assertIn('review not passed',self.run_cli('ready',*common,expected=1))
        capture=self.run_cli('capture',*common)['capture']
        self.run_cli('record',*common,'--capture',capture,'--kind','review','--review-stage','broad','--pass-model','opus','--run-ref','opus-audit','--evidence','https://example.invalid/opus','--outcome','pass','--reviewed-head',self.head,'--pr-reviews','0')
        self.run_cli('ready',*common)
        self.run_cli('status',*common,*common,expected=2)
        self.load()
        self.state['contents'][packet]=self.state['contents'][packet].replace('Phase: implementing','Phase: plan-gate').replace('Plan Commit: '+fields['Plan Commit'],'Plan Commit: pending')
        self.state['comments']=[]
        self.state['pr']['draft']=True
        self.save()
        waiting=self.run_cli('status',*common)
        self.assertIn('Plan Gate incomplete',waiting['blockers'])
        self.assertIn('Plan Gate incomplete',self.run_cli('ready',*common,expected=1))
        self.assertIn('Plan Gate incomplete',self.run_cli('capture',*common,expected=1))
        self.assertIn('Plan Gate incomplete',self.run_cli('merge',*common,expected=1))


    def test_workflow_minimum_one_rejected(self):
        packet,_=self.configure_packet(**{'Final Review Minimum':'1'})
        self.state['files']=[dict(filename='scripts/pr-gate.py',status='modified'),dict(filename=packet,status='added')];self.save()
        for action in ('status','ready'):
            self.assertIn('required Double Audit minimum is 2',self.run_cli(action,'--packet',packet,expected=1))

    def test_r4_minimum_one_rejected(self):
        packet,_=self.configure_packet(**{'Risk':'R4','Human Gate':'ready,merge,r4','Final Review Minimum':'1'})
        for action in ('status','ready'):
            self.assertIn('R4 gates missing',self.run_cli(action,'--packet',packet,expected=1))

    def test_r4_approval_gate_cannot_be_omitted(self):
        packet,_=self.configure_packet(**{'Risk':'R4'})
        for action in ('status','ready'):
            self.assertIn('R4 gates missing',self.run_cli(action,'--packet',packet,expected=1))

    def test_codex_only_r3_ui_minimum_one_accepted(self):
        # T-H7a: Execution Mode no longer changes the review count; only R4 / workflow require 2.
        packet,_=self.configure_packet(**{'Execution Mode':'codex-only','Final Review Minimum':'1'})
        self.state['files']=[dict(filename='src/features/example/view.tsx',status='modified'),dict(filename=packet,status='added')];self.save()
        status=self.run_cli('status','--packet',packet)
        self.assertFalse([b for b in status['blockers'] if 'minimum' in b.lower()],status['blockers'])

    def assert_rules_blocked(self):
        self.save()
        self.assertTrue(self.run_cli('status')['blockers'])
        self.run_cli('ready',expected=1)
        self.load();self.state['pr']['draft']=False;self.save()
        self.run_cli('merge',expected=1)
        self.assertFalse(any(call[0]=='pr' for call in self.load()['calls']))

    def add_rule_defaults(self, additions):
        # API detail is separate from both the main contents and effective rules.
        self.state['policy']=copy.deepcopy(self.state['policy'])
        self.state['policy']['rules'][2]['parameters'].update(copy.deepcopy(additions))

    def test_rules_accept_observed_defaults(self):
        original=copy.deepcopy(self.state)
        # MG-D1a: observed response literals, not copied from the desired policy.
        for additions in ({}, {'required_reviewers': []},
                          {'require_extra_approval_for_unattributed_changes': True},
                          {'required_reviewers': [], 'require_extra_approval_for_unattributed_changes': True}):
            with self.subTest(additions=additions):
                self.state=copy.deepcopy(original);self.add_rule_defaults(additions);self.save()
                self.assertEqual(self.run_cli('status')['blockers'],[])
                self.run_cli('ready');self.run_cli('merge')
                self.assertTrue(self.load()['pr']['merged'])

    def test_rules_reject_default_value_or_type_drift(self):
        original=copy.deepcopy(self.state)
        for key,values in (
            ('required_reviewers', [[{}], None, {}, '[]', False, 0]),
            ('require_extra_approval_for_unattributed_changes', [False, None, 'true', 0, 1, [], {}]),
        ):
            for value in values:
                with self.subTest(key=key,value=value):
                    self.state=copy.deepcopy(original)
                    self.add_rule_defaults({'required_reviewers': [], 'require_extra_approval_for_unattributed_changes': True})
                    self.state['policy']['rules'][2]['parameters'][key]=value
                    self.assert_rules_blocked()

    def test_rules_defaults_preserve_drift_rejection(self):
        self.add_rule_defaults({'required_reviewers': [], 'require_extra_approval_for_unattributed_changes': True})
        original=copy.deepcopy(self.state);rules=original['policy']['rules']
        changes=[
            (('rules',2,'parameters','unknown_default'), []),
            (('rules',3,'parameters','required_reviewers'), []),
            (('rules',2,'parameters','allowed_merge_methods'), list(reversed(rules[2]['parameters']['allowed_merge_methods']))),
            (('rules',2,'parameters','required_review_thread_resolution'), True),
            (('rules',3,'parameters','strict_required_status_checks_policy'), False),
            (('rules',3,'parameters','required_status_checks'), [{'context':'Other','integration_id':15368}]),
            (('rules',3,'parameters','required_status_checks'), [{'context':'Merge gate','integration_id':1}]),
            (('rules',), rules[1:]),
            (('rules',), rules[:1]+rules[2:]),
            (('rules',), rules[:2]+rules[3:]),
            (('rules',), list(reversed(rules))),
            (('name',), 'other-policy'),
            (('target',), 'tag'),
            (('enforcement',), 'evaluate'),
            (('conditions','ref_name','include'), ['refs/heads/other']),
            (('conditions','ref_name','exclude'), ['refs/heads/main']),
            (('bypass_actors',), [{'actor_id':1,'actor_type':'RepositoryRole','bypass_mode':'always'}]),
        ]
        for path,value in changes:
            with self.subTest(path=path,value=value):
                self.state=copy.deepcopy(original);target=self.state['policy']
                for key in path[:-1]:target=target[key]
                target[path[-1]]=copy.deepcopy(value)
                self.assert_rules_blocked()

    def test_rules_keep_explicit_desired_defaults(self):
        original=copy.deepcopy(self.state)
        for key,expected,other in (
            ('required_reviewers', [], [{}]),
            ('require_extra_approval_for_unattributed_changes', False, True),
        ):
            for matches,value in ((True,expected),(False,other)):
                with self.subTest(key=key,matches=matches):
                    self.state=copy.deepcopy(original)
                    desired=copy.deepcopy(original['policy']);desired['rules'][2]['parameters'][key]=expected
                    self.state['pr']['base']['sha']=B
                    self.state['snapshots']={B:{g.POLICY:json.dumps(desired)}}
                    self.state['contents'][g.POLICY]='{}'  # Only the main snapshot is authoritative.
                    self.state['policy']=copy.deepcopy(desired)
                    self.state['policy']['rules'][2]['parameters'][key]=value
                    if matches:
                        self.save();self.assertEqual(self.run_cli('status')['blockers'],[])
                        self.run_cli('ready');self.run_cli('merge')
                    else:self.assert_rules_blocked()

    def test_rules_leave_inputs_unchanged(self):
        desired=json.loads(self.state['contents'][g.POLICY])
        self.add_rule_defaults({'required_reviewers': [], 'require_extra_approval_for_unattributed_changes': True})
        detail=self.state['policy'];effective=self.state['effective']
        before=copy.deepcopy((desired,detail,effective))
        gate=object.__new__(g.Gate);gate.endpoint='repos/'+g.REPO
        with patch.object(gate,'contents',return_value='main policy'), \
             patch.object(g,'decode_json',return_value=desired), \
             patch.object(g,'api',side_effect=[[effective],detail]):
            gate.rules(self.state['pr'])
        self.assertEqual((desired,detail,effective),before)

    def test_rules_reject_strict_false(self):
        for rule in self.state['effective']:
            if rule['type']=='required_status_checks':
                rule['parameters']['strict_required_status_checks_policy']=False
        # Desired/detail remain strong: each fresh response must independently be safe.
        self.state['policy']=json.loads(self.state['contents'][g.POLICY])
        self.assert_rules_blocked()

    def test_rules_reject_bypass(self):
        self.state['policy']['bypass_actors']=[{'actor_id':1,'actor_type':'RepositoryRole','bypass_mode':'always'}]
        self.assert_rules_blocked()

    def test_rules_reject_inactive_enforcement(self):
        self.state['policy']['enforcement']='evaluate'
        self.assert_rules_blocked()

    def test_rules_reject_parameter_drift(self):
        self.state['policy']['rules'][2]['parameters']['required_review_thread_resolution']=True
        self.assert_rules_blocked()

    def test_bad_rules_checks_latest_run(self):
        for group,change in [('effective',[]),('checks',[]),('checks',[dict(name='Merge gate',app=dict(id=1),status='completed',conclusion='success')]),('checks',[dict(name='Merge gate',app=dict(id=15368),status='completed',conclusion='skipped')])]:
            original=copy.deepcopy(self.state[group]);self.state[group]=change;self.save()
            self.assertTrue(self.run_cli('status')['blockers']);self.state[group]=original
        self.state['runs'].append(self.state['runs'][0]|dict(id=11,status='in_progress',conclusion=None));self.save()
        self.assertTrue(self.run_cli('status')['blockers'])
    def test_offline_bad_repo_input_and_race(self):
        self.state['offline']=True;self.save();self.run_cli('status',expected=2)
        self.state.pop('offline');self.save();self.run_cli('status','--repo','wrong/repo',expected=2)
        self.run_cli('status','--pr','-1',expected=2)
        self.state['head_race_at']=2;self.save();self.run_cli('capture',expected=1)
    def test_merge_match_head_race(self):
        self.state['pr']['draft']=False;self.state['merge_race']=True;self.save()
        self.run_cli('merge',expected=2);self.assertFalse(self.load()['pr']['merged'])
    def test_shell_branch_is_argv_data(self):
        marker=self.root/'owned'
        branch=f'feature;touch {marker}'
        self.state['pr']['head']['ref']=branch;self.state['runs'][0]['head_branch']=branch;self.save()
        self.run_cli('status');self.assertFalse(marker.exists())
    def test_legacy_record_stops_before_write(self):
        # D-150 Revisit: exercise the real reader, not a stubbed snapshot.
        self.state['pr']['body']='Risk: R0（目視: 要）';self.save()
        capture=self.run_cli('capture','--manual','required')['capture']
        body=g.MARKER+'\n```json\n'+json.dumps(good_record()|dict(repo=LEGACY))+'\n```'
        comments=[dict(id=1,user=dict(login=g.OWNER),body=body,updated_at='today')]
        self.state.update(calls=[],comments=comments);self.save()
        error=self.run_cli('record','--manual','required','--capture',capture,'--kind','manual',
                           '--outcome','pass','--evidence','https://example.invalid/manual',expected=2)
        self.assertIn('record belongs to another repo/PR',error)
        self.assertEqual(self.load()['comments'],comments)
        self.assertTrue(all(c[0]=='api' and 'GET' in c for c in self.state['calls']))
    def test_required_manual_record_and_comment_only_write(self):
        self.state['pr']['body']='Risk: R0（目視: 要）';self.save()
        capture=self.run_cli('capture','--manual','required')['capture']
        self.run_cli('ready','--manual','required',expected=1)
        self.run_cli('record','--manual','required','--capture',capture,'--kind','manual','--outcome','pass','--evidence','https://example.invalid/manual')
        self.run_cli('ready','--manual','required')
        self.assertEqual(len(self.load()['comments']),1)
        self.run_cli('record','--manual','required','--capture',capture,'--kind','manual','--outcome','pass','--evidence','x',expected=1)
    def test_low_risk_execution_change_rejected(self):
        self.state['files']=[dict(filename='scripts/pr-gate.py',status='modified')];self.save();self.run_cli('status',expected=1)

class HelperVersion(unittest.TestCase):
    # SPEC-WF-HARNESS5-D2: the helper runs only when its bytes equal the PR base's scripts/pr-gate.py.
    setUp=CLI.setUp;tearDown=CLI.tearDown;save=CLI.save;load=CLI.load;run_cli=CLI.run_cli
    CHANGED=HELPER_TEXT+'\n'  # One trailing byte: normalizing (rstrip, newline folding) must still differ.
    def captures(self):return sorted((self.repo/'.local/pr-gate').glob('*.json'))
    def test_mismatch_blocks_every_action(self):
        self.state['pr']['body']='Risk: R0（目視: 要）';self.save()
        capture=self.run_cli('capture','--manual','required')['capture']
        self.load();self.state['contents'][HELPER]=self.CHANGED;self.state['calls']=[];self.save()
        before=self.captures()
        for action,extra in (('status',()),('capture',()),('ready',()),('merge',()),
                             ('record',('--capture',capture,'--kind','manual','--outcome','pass','--evidence','https://example.invalid/manual'))):
            with self.subTest(action=action):
                if action=='merge':self.load();self.state['pr']['draft']=False;self.save()
                error=self.run_cli(action,'--manual','required',*extra,expected=1)
                self.assertIn('helper differs from base '+self.head,error)
                self.assertIn('git show '+self.head+':scripts/pr-gate.py',error)
        calls=self.load()['calls']
        self.assertFalse([c for c in calls if c[0]=='pr' or 'POST' in c or 'PATCH' in c],calls)
        self.assertEqual(self.state['comments'],[])
        self.assertEqual(self.captures(),before)
    def test_mismatch_command_is_complete(self):
        # T5-1 / D-107 (5): the recovery command restores the original argv, quoted for the shell.
        self.state['pr']['body']='Risk: R0（目視: 要）';self.save()
        capture=self.run_cli('capture','--manual','required')['capture']
        self.load();self.state['contents'][HELPER]=self.CHANGED;self.save()
        extra=('record','--manual','required','--capture',capture,'--kind','manual','--outcome','pass','--evidence',"a b; touch x 'q'")
        error=self.run_cli(*extra,expected=1)
        self.assertNotIn('…',error)
        tail=error.split('python3 "${TMPDIR:-/tmp}/pr-gate-base.py" ',1)[1]
        self.assertEqual(shlex.split(tail),[extra[0],'--pr','7','--risk','R0','--manual','not-required','--json',*extra[1:]])
    def test_same_bytes_passes(self):
        self.assertEqual(self.run_cli('status')['blockers'],[])
    def test_base_fetch_failure_exit_2(self):
        self.state['http_error_path']='/contents/'+HELPER;self.save()
        self.run_cli('status',expected=2)
    def test_compares_base_not_head(self):
        self.state['pr']['base']['sha']=B
        for base,head,expected in ((HELPER_TEXT,self.CHANGED,0),(self.CHANGED,HELPER_TEXT,1)):
            with self.subTest(base_changed=expected==1):
                self.state['snapshots']={B:{HELPER:base}};self.state['contents'][HELPER]=head;self.save()
                result=self.run_cli('status',expected=expected)
                if expected:self.assertIn('helper differs from base '+B,result)
                else:self.assertEqual(result['blockers'],[])

class ReviewedHead(unittest.TestCase):
    # SPEC-WF-HARNESS5-D8: a review record binds to the head the reviewer audited.
    tearDown=CLI.tearDown;save=CLI.save;load=CLI.load;run_cli=CLI.run_cli
    packet_text=staticmethod(CLI.packet_text);configure_packet=CLI.configure_packet
    def review(self,stage,run,reviewed,expected=0,outcome='pass',pr_reviews=0):
        common=('--packet',self.packet)
        capture=self.run_cli('capture',*common)['capture']
        extra=('--reviewed-head',reviewed) if reviewed is not None else ()
        extra+=('--pr-reviews',str(pr_reviews)) if pr_reviews is not None else ()
        return self.run_cli('record',*common,'--capture',capture,'--kind','review','--review-stage',stage,'--pass-model',run,
                            '--run-ref',run,'--evidence','https://example.invalid/'+run,'--outcome',outcome,*extra,expected=expected)
    def setUp(self):
        CLI.setUp(self)
        self.packet,_=self.configure_packet()
        self.state['files']=[dict(filename='scripts/pr-gate.py',status='modified'),dict(filename=self.packet,status='added')];self.save()
    def broad_then_push(self):
        # Broad passes at H1, then a fix is pushed: H2 needs a closure.
        self.review('broad','sonnet',self.head,outcome='pending');self.review('broad','opus',self.head)
        self.audited=self.head
        self.git('commit','--allow-empty','-qm','fix');self.head=self.git('rev-parse','HEAD')
        self.load();self.state['pr']['head']['sha']=self.head;self.state['runs'][0]['head_sha']=self.head;self.save()
        return copy.deepcopy(self.load()['comments'])
    def amend(self):
        # A Gated Amendment registered after the broad changes the Plan contract.
        self.load();self.state['contents'][self.packet]=self.state['contents'][self.packet].replace('Amendments: none','Amendments: '+self.audited);self.save()
    def push(self):
        self.git('commit','--allow-empty','-qm','next');self.head=self.git('rev-parse','HEAD')
        self.load();self.state['pr']['head']['sha']=self.head;self.state['runs'][0]['head_sha']=self.head;self.save()
    def blockers(self):return self.run_cli('status','--packet',self.packet)['blockers']
    def test_status_after_amendment_names_fresh_broad(self):
        # T1-2 / D-107 (3)
        self.broad_then_push();self.amend()
        blockers=self.blockers()
        self.assertIn(FRESH_BROAD,blockers);self.assertNotIn('stale head/base in workflow record',blockers)
    def test_closure_after_amendment_says_fresh_broad(self):
        # T1-3 / D-107 (3)
        before=self.broad_then_push();self.amend()
        self.assertIn(FRESH_BROAD,self.review('closure','closure',self.head,expected=1))
        self.assertEqual(self.load()['comments'],before)
    def test_status_after_amendment_and_manual_names_broad_required(self):
        # T1-5 / D-107 (3): record() drops the old-contract broad (broad=None); status names the broad to record.
        manual=lambda text:text.replace('- Human Gate: ready,merge\n','- Human Gate: ready,merge,manual\n')
        self.state['contents'][self.packet]=manual(self.state['contents'][self.packet])
        self.state['snapshots'][self.plan_ref][self.packet]=manual(self.state['snapshots'][self.plan_ref][self.packet]);self.save()
        self.broad_then_push();self.amend()
        capture=self.run_cli('capture','--packet',self.packet)['capture']
        self.run_cli('record','--packet',self.packet,'--capture',capture,'--kind','manual','--outcome','pass','--evidence','https://example.invalid/manual')
        blockers=self.blockers()
        self.assertEqual(blockers[0],BROAD_REQUIRED)
        self.assertFalse([b for b in blockers if b in ('review not passed',FRESH_BROAD)],blockers)
        # H3 with the record left at H2: the missing broad is still named before stale head/base.
        self.push()
        self.assertEqual(self.blockers()[0],BROAD_REQUIRED)
    # D-107 (4): --pr-reviews must equal the PR reviews with a body on the reviewed head.
    def item(self,id,body='summary',commit=None,**extra):
        return dict(id=id,commit_id=commit or self.head,body=body,state='COMMENTED',submitted_at=f'2026-10-05T01:{id%60:02d}:00Z')|extra
    def put_reviews(self,*reviews):self.load();self.state['reviews']=list(reviews);self.save()
    def writes(self):return [c for c in self.load()['calls'] if 'POST' in c or 'PATCH' in c]
    def mismatch(self,declared,listed):
        return (f'--pr-reviews {declared} but the reviewed head has {len(listed)} PR reviews with a body; read each before recording: '
                +', '.join(f'id={i} submitted_at={t}' for i,t in listed))
    def test_pr_reviews_undercount_rejected(self):
        # T2-1: a pending first audit reaches the write, so a count check moved after it would add a comment.
        self.put_reviews(self.item(101),self.item(102))
        error=self.review('broad','sonnet',self.head,expected=1,outcome='pending',pr_reviews=1)
        self.assertIn(self.mismatch(1,[(101,'2026-10-05T01:41:00Z'),(102,'2026-10-05T01:42:00Z')]),error)
        self.assertEqual(self.load()['comments'],[]);self.assertEqual(self.writes(),[])
    def test_pr_reviews_match_records(self):
        # T2-2
        self.put_reviews(self.item(101),self.item(102))
        self.review('broad','sonnet',self.head,pr_reviews=2,outcome='pending')
        self.assertEqual(len(self.load()['comments']),1)
    def test_pr_reviews_count_only_body_on_reviewed_head(self):
        # T2-3: empty, blank and null bodies and another head's review are not counted.
        self.put_reviews(self.item(101),self.item(102,body=''),self.item(103,body='  \n'),self.item(104,body=None),self.item(105,commit=OLD))
        self.assertIn(self.mismatch(2,[(101,'2026-10-05T01:41:00Z')]),self.review('broad','sonnet',self.head,expected=1,pr_reviews=2))
        self.assertEqual(self.load()['comments'],[])
        self.review('broad','sonnet',self.head,pr_reviews=1,outcome='pending')
        self.assertEqual(len(self.load()['comments']),1)
    def test_pr_reviews_overcount_and_closure_rejected(self):
        # T2-4
        self.assertIn(self.mismatch(1,[]),self.review('broad','sonnet',self.head,expected=1,pr_reviews=1))
        self.assertEqual(self.load()['comments'],[])
        before=self.broad_then_push()
        self.put_reviews(self.item(201))
        self.assertIn(self.mismatch(0,[(201,'2026-10-05T01:21:00Z')]),self.review('closure','closure',self.head,expected=1,pr_reviews=0))
        self.assertEqual(self.load()['comments'],before)
        self.review('closure','closure',self.head,pr_reviews=1)
        self.assertNotEqual(self.load()['comments'],before)
    def test_pr_reviews_missing_negative_or_unavailable(self):
        # T2-5
        for value in (None,-1):
            with self.subTest(value=value):
                error=self.review('broad','sonnet',self.head,expected=2,pr_reviews=value)
                self.assertIn('review needs --pr-reviews (count of PR reviews with a body on the reviewed head)',error)
        self.load();self.state['http_error_path']='/reviews';self.save()
        self.review('broad','sonnet',self.head,expected=2,pr_reviews=0)
        self.assertEqual(self.load()['comments'],[]);self.assertEqual(self.writes(),[])
    def test_reviewed_head_checked_before_pr_reviews(self):
        # T2-6 / D-099 D8: the reviewed head is checked before the reviews are read.
        self.put_reviews(self.item(101))
        self.assertIn('reviewed head differs from capture head',self.review('broad','sonnet',OLD,expected=1,pr_reviews=5))
        self.assertFalse([c for c in self.load()['calls'] if any('/reviews' in a for a in c)])
    def test_pr_reviews_pending_review_listed(self):
        # T2-7: a PENDING review has no submitted_at (or null) and is still counted and listed.
        pending=self.item(302,state='PENDING');del pending['submitted_at']
        self.put_reviews(self.item(301),pending,self.item(303,state='PENDING',submitted_at=None))
        error=self.review('broad','sonnet',self.head,expected=1,pr_reviews=1)
        self.assertIn(self.mismatch(1,[(301,'2026-10-05T01:01:00Z'),(302,'not-submitted'),(303,'not-submitted')]),error)
        self.assertEqual(self.load()['comments'],[]);self.assertEqual(self.writes(),[])
    def test_pr_reviews_counted_across_pages(self):
        # T2-8: every page is counted, not only the first.
        self.load();self.state['review_pages']=[[self.item(401)]+[self.item(500+i,body='') for i in range(99)],[self.item(402)]];self.save()
        self.review('broad','sonnet',self.head,expected=1,pr_reviews=1)
        self.assertEqual(self.load()['comments'],[])
        self.review('broad','sonnet',self.head,pr_reviews=2,outcome='pending')
        self.assertEqual(len(self.load()['comments']),1)
    def test_broad_mismatch_rejected(self):
        self.assertIn('reviewed head differs from capture head',self.review('broad','sonnet',OLD,expected=1))
        self.assertEqual(self.load()['comments'],[])
    def test_closure_mismatch_rejected(self):
        before=self.broad_then_push()
        self.assertIn('reviewed head differs from capture head',self.review('closure','closure',self.audited,expected=1))
        self.assertEqual(self.load()['comments'],before)
    def test_missing_reviewed_head_exit_2(self):
        for value in (None,'abc'):
            with self.subTest(value=value):self.review('broad','sonnet',value,expected=2)
        self.assertEqual(self.load()['comments'],[])
    # MG-D13: after the broad, main gains a docs commit and the lane merges it like a sync.
    def broad_then_sync(self):
        self.review('broad','sonnet',self.head,outcome='pending');self.review('broad','opus',self.head)
        self.audited=self.head;base=self.load()['pr']['base']['sha']
        self.git('switch','-qc','upstream',base);(self.repo/'docs').mkdir(exist_ok=True);(self.repo/'docs/b.md').write_text('b\n')
        self.git('add','docs/b.md');self.git('commit','-qm','main docs');base=self.git('rev-parse','HEAD')
        self.git('switch','-q','feature');self.git('-c','merge.directoryRenames=false','merge','--no-ff','-q','-m','sync','upstream')
        self.head=self.git('rev-parse','HEAD')
        self.load();self.state['pr']['head']['sha']=self.head;self.state['pr']['base']['sha']=base
        self.state['runs'][0]['head_sha']=self.head;self.save()
        return copy.deepcopy(self.state['comments'])
    def sync_record(self,*extra,expected=0):
        capture=self.run_cli('capture','--packet',self.packet)['capture']
        return self.run_cli('record','--packet',self.packet,'--capture',capture,'--kind','review','--review-stage','sync',*extra,expected=expected)
    def test_sync_stage_records_machine_closure(self):
        # S1: argv reaches the helper and the PATCH body carries the sync closure; Ready then passes.
        self.broad_then_sync();before=len(self.writes())
        self.sync_record('--outcome','pass')
        self.assertEqual([c for c in self.writes()[before:] if 'PATCH' in c],self.writes()[before:])
        self.assertEqual(len(self.writes())-before,1)
        record=json.loads(self.state['comments'][0]['body'].split('```json\n')[1].split('\n```')[0])
        self.assertEqual(record['review']['closure'],dict(head=self.head,base=self.state['pr']['base']['sha'],sync_from=self.audited))
        self.assertEqual(self.blockers(),[])
        self.run_cli('ready','--packet',self.packet)
    def test_sync_stage_rejects_audit_arguments(self):
        # S5: audit arguments and a non-pass outcome are input errors, written nowhere.
        before=self.broad_then_sync()
        for extra in (('--pass-model','opus'),('--run-ref','r'),('--evidence','https://example.invalid/x'),
                      ('--reviewed-head',self.head),('--pr-reviews','0')):
            with self.subTest(extra=extra[0]):self.sync_record('--outcome','pass',*extra,expected=2)
        self.sync_record('--outcome','pending',expected=2)
        self.assertEqual(self.load()['comments'],before)
    def test_sync_stage_stops_on_posted_review(self):
        # S8 / D-107: a posted review with a body on the current head (counted on every page) stops the sync closure.
        before=self.broad_then_sync();writes=self.writes()
        self.load();self.state['review_pages']=[[self.item(601,body='')]*99+[self.item(602,body='')],[self.item(603)]];self.save()
        error=self.sync_record('--outcome','pass',expected=1)
        for text in ('id=603','submitted_at=2026-10-05T01:03:00Z','--review-stage closure','--pr-reviews 1'):self.assertIn(text,error)
        self.assertEqual(self.load()['comments'],before);self.assertEqual(self.writes(),writes)
    def test_matching_head_records(self):
        self.broad_then_push()
        self.review('closure','closure',self.head)
        record=json.loads(self.load()['comments'][0]['body'].split('```json\n')[1].split('\n```')[0])
        self.assertEqual((record['review']['broad']['head'],record['review']['closure']['head']),(self.audited,self.head))
        self.run_cli('ready','--packet',self.packet)

MINE='docs/plans/2026-09-14-fixture.md'; OTHER='docs/plans/2026-09-13-other.md'
TOUCH='PR diff must touch exactly the --packet active packet'
LEAVE='packet leaving docs/plans must move to docs/archive/plans in this PR'

class PacketScope(unittest.TestCase):
    # SPEC-WF-PARALLEL-FRICTION D1..D3: the PR binds to the active packets its own diff touches.
    # Borrows CLI's fixture by attribute: subclassing CLI would run every CLI test a second time.
    setUp=CLI.setUp;tearDown=CLI.tearDown;save=CLI.save;load=CLI.load;run_cli=CLI.run_cli
    packet_text=staticmethod(CLI.packet_text);configure_packet=CLI.configure_packet
    def phase(self,path,phase):self.state['contents'][path]=self.packet_text({'Phase':phase,'Risk':'R3'})
    def diff(self,*entries):
        self.state['files']=[dict(filename='docs/example.md',status='modified')]+[dict(zip(('status','filename','previous_filename'),e)) for e in entries]
        self.save()
    def archive(self,path):return 'docs/archive/plans/'+Path(path).name
    def fetched(self,path):return any('/contents/'+path+'?' in ' '.join(call) for call in self.load()['calls'])

    def test_other_lane_packet_in_head_r2_passes(self):
        self.configure_packet();self.phase(OTHER,'implementing')
        self.state['packets']=[dict(type='file',name=Path(p).name,path=p) for p in (OTHER,MINE)];self.save()
        status=self.run_cli('status','--packet',MINE)
        self.assertFalse([b for b in status['blockers'] if 'packet' in b],status['blockers'])
    def test_two_active_packets_in_diff_rejected(self):
        self.configure_packet();self.phase(OTHER,'implementing');self.diff(('added',MINE),('added',OTHER))
        self.assertIn(TOUCH,self.run_cli('status','--packet',MINE,expected=1))
    def test_diff_across_pages_rejected(self):
        self.configure_packet();self.phase(OTHER,'implementing')
        self.state['file_pages']=[[dict(filename='docs/example.md',status='modified'),dict(filename=MINE,status='added')],[dict(filename=OTHER,status='added')]]
        self.save()
        self.assertIn(TOUCH,self.run_cli('status','--packet',MINE,expected=1))
    def test_packet_argument_mismatch_rejected(self):
        self.configure_packet();self.phase(OTHER,'implementing');self.diff(('added',OTHER))
        self.assertIn(TOUCH,self.run_cli('status','--packet',MINE,expected=1))
    def test_r2_archiving_other_lane_packet_rejected(self):
        self.configure_packet();self.phase(self.archive(OTHER),'archive')
        self.diff(('added',MINE),('renamed',self.archive(OTHER),OTHER))
        self.assertIn(TOUCH,self.run_cli('status','--packet',MINE,expected=1))
    def test_rename_inside_plans_counts_both_paths(self):
        self.configure_packet();self.diff(('renamed',MINE,OTHER))
        self.assertIn(TOUCH,self.run_cli('status','--packet',MINE,expected=1))
    def test_r0_closeout_archive_move_passes(self):
        x,y,z='docs/plans/2026-09-10-x.md','docs/plans/2026-09-11-y.md','docs/plans/2026-09-12-z.md'
        for path in (x,y):self.phase(self.archive(path),'archive')
        self.phase(z,'implementing')
        self.state['packets']=[dict(type='file',name=Path(z).name,path=z)]
        self.diff(('renamed',self.archive(x),x),('renamed','docs/archive/plans/test-matrices/2026-09-10-x.md','docs/plans/test-matrices/2026-09-10-x.md'),
                  ('removed',y),('added',self.archive(y)),('modified','docs/Plans.md'))
        self.assertEqual(self.run_cli('status')['blockers'],[])
        self.run_cli('ready');self.run_cli('merge')
        self.assertTrue(self.load()['pr']['merged'])
        # AR1: the move alone is checked; the archive copy's Phase line is no longer read.
        self.assertFalse(self.fetched(self.archive(x)) or self.fetched(self.archive(y)))
    def test_r0_closeout_reported_as_remove_and_add_passes(self):
        self.phase(self.archive(OTHER),'archive');self.diff(('removed',OTHER),('added',self.archive(OTHER)))
        self.assertEqual(self.run_cli('status')['blockers'],[])
    def test_r0_edit_of_active_packet_rejected(self):
        # D-145 (5): an added packet is active and needs --packet (rewritten: 'modified' now means merged, see AR4).
        self.phase(OTHER,'implementing');self.diff(('added',OTHER))
        self.assertIn('R2+ active packet requires --packet',self.run_cli('status',expected=1))
    def test_r0_typo_in_merged_packet_passes(self):
        # AR4: a merged packet (in the base tree, so 'modified') is fixed on the R0 route without --packet.
        self.phase(OTHER,'implementing');self.diff(('modified',OTHER))
        self.assertEqual(self.run_cli('status')['blockers'],[])
        self.diff(('modified',OTHER),('added',MINE))
        self.assertIn('R2+ active packet requires --packet',self.run_cli('status',expected=1))
    def test_r0_packet_deletion_without_archive_rejected(self):
        self.state['http_error_path']='/contents/'+self.archive(OTHER)  # GitHub 404: the archive is absent.
        self.diff(('removed',OTHER))
        self.assertIn(LEAVE,self.run_cli('status',expected=1))
        self.assertFalse(self.fetched(self.archive(OTHER)))
    def test_r0_removal_with_preexisting_archive_rejected(self):
        a,b='docs/plans/2026-01-01-a.md','docs/plans/2026-01-02-b.md'
        self.phase(self.archive(a),'archive');self.phase(b,'implementing');self.diff(('removed',a))
        for action in ('status','ready'):
            self.assertIn(LEAVE,self.run_cli(action,expected=1))
        self.assertFalse(self.fetched(self.archive(a)))
    def test_r0_archive_move_without_phase_archive_passes(self):
        # AR1 (rewritten from the Phase archive rejection): #215's move passes whatever the Phase line says.
        self.phase(self.archive(OTHER),'implementing');self.diff(('renamed',self.archive(OTHER),OTHER))
        self.assertEqual(self.run_cli('status')['blockers'],[])
    def test_archive_move_reads_no_archive_contents(self):
        # AR1 (rewritten from the archive-fetch failure): the move needs no archive read, so a 404 there cannot matter;
        # a move out of docs/plans to anywhere but the same-named archive still stops.
        self.state['http_error_path']='/contents/'+self.archive(OTHER)
        self.diff(('renamed',self.archive(OTHER),OTHER))
        self.assertEqual(self.run_cli('status')['blockers'],[])
        self.diff(('renamed','docs/elsewhere/'+Path(OTHER).name,OTHER))
        self.assertIn(LEAVE,self.run_cli('status',expected=1))
    def test_packet_scope_does_not_list_docs_or_read_plans(self):
        self.run_cli('status')
        self.configure_packet();self.run_cli('status','--packet',MINE)
        calls=[' '.join(call) for call in self.load()['calls']]
        for path in ('/contents/docs?','/contents/docs/plans?','/contents/docs/Plans.md'):
            self.assertFalse([c for c in calls if path in c],path)
    def test_unknown_file_status_is_input_error(self):
        self.diff(('moved','docs/plans/2026-09-13-other.md'))
        self.assertIn('unknown PR file status',self.run_cli('status',expected=2))
    def test_truncated_diff_rejected(self):
        for count,expected in ((3000,1),(2999,0)):
            with self.subTest(count=count):
                self.state['files']=[dict(filename=f'docs/x{i}.md',status='modified') for i in range(count)];self.save()
                result=self.run_cli('status',expected=expected)
                if expected:self.assertIn('PR diff unavailable or truncated',result)

# D-185: the defined files as this checkout has them, markers included.
AGENTS_TEXT=(ROOT/'AGENTS.md').read_text();WF='docs/DEV_WORKFLOW.md';WF_TEXT=(ROOT/WF).read_text()
ROUTE='R3 の packet で起票する';RETRY='再実行し、続くなら取得の原因を直す';SYNC_HINT='main を取り込んでいなければ先に同期する'
def region(text,name):
    start=text.index(f'<!-- protected:{name} -->\n');return text[start:text.index('<!-- /protected -->\n',start)+len('<!-- /protected -->\n')]
# D-186 (S1): one plain sentence added under the level-1 heading, before the first level-2 heading.
def plain_edit(text):return text.replace('\n## ','\n足した文。\n\n## ',1)
ENTRY='は変えてよい行でない（変えてよい行は普通の文・表の行・list の項目・空行で、生 HTML を含まない）'
NOT_SIMPLE='が単純な形でない（'

class Protected(unittest.TestCase):
    """AC1..AC4 / D-185 (S2, S3): the no-packet route against the protected scope, through the CLI and the fake gh."""
    tearDown=CLI.tearDown;save=CLI.save;load=CLI.load;run_cli=CLI.run_cli;packet_text=CLI.__dict__['packet_text']
    def setUp(self):
        CLI.setUp(self)
        self.base=self.head;self.git('commit','--allow-empty','-qm','head');self.head=self.git('rev-parse','HEAD')
        self.state['pr']['base']['sha']=self.base;self.state['pr']['head']['sha']=self.head;self.state['runs'][0]['head_sha']=self.head
        self.save()
    def case(self,risk,files,head=None,base=None,expected=0,action='status',**state):
        """files: (status, filename[, previous_filename]); head and base: {path: text} at the PR head and base."""
        self.load();s=self.state;s['pr']['body']=f'Risk: {risk}（目視: 不要）'
        s['files']=[dict(zip(('status','filename','previous_filename'),f)) for f in files]
        s['contents'].update(head or {});s['snapshots']={self.base:dict(head or {})|(base or {})};s['calls']=[]
        s.pop('tree',None)  # D-186 (S4b): a tree given to one case must not serve the next (every changed path is read)
        s.update(state);self.save()
        return self.run_cli(action,'--risk',risk,expected=expected)
    def fetched(self,path):return sum('/contents/'+path+'?' in ' '.join(c) for c in self.load()['calls'])
    def stops(self,risk,files,*texts,route=ROUTE,**kw):
        error=self.case(risk,files,expected=1,**kw)
        for text in (*texts,route):self.assertIn(text,error)
        return error
    def entry(self,path,head,base,line,version='head',risk='R1'):
        """D-186 (S1): the entrance stop names the version, the line number and text, the plain forms and the sync hint."""
        error=self.stops(risk,[('modified',path)],head={path:head},base={path:base})
        number=[base,head][version=='head'].split('\n').index(line)+1
        self.assertIn(f'{path} の {version} の {number} 行目 {line!r} {ENTRY}。{ROUTE}。{SYNC_HINT}',error)
        return error
    def later(self,path,text,reason,sync=False,files=None):
        """D-186 (S1): a later check, on base and head that carry the same anomaly with one plain sentence changed."""
        self.assertIsNone(g.simple(text))
        error=self.stops('R1',files or [('modified',path)],reason,head={path:plain_edit(text)},base={path:text})
        (self.assertIn if sync else self.assertNotIn)(SYNC_HINT,error)
        self.assertNotIn(ENTRY,error)
    def minimum(self,risk,files,**kw):
        self.assertEqual(self.case(risk,files,**kw)['blockers'],['workflow record missing'] if risk=='R2' else [])
        return json.loads(Path(self.case(risk,files,action='capture',**kw)['capture']).read_text())['requirements']['minimum']

    def test_r1_harness_docs_outside_protected_pass(self):
        # AC1: harness docs outside the protected scope pass R1, a defined file changed outside its markers included.
        head=AGENTS_TEXT.replace('## Session Start\n','## Session Start\n\n足した文。\n',1)
        files=[('modified','AGENTS.md'),('modified','docs/templates/plan-packet.md'),('added','.claude/commands/new.md')]
        heads={'AGENTS.md':head,'.claude/commands/new.md':'本文だけの command。\n'}  # D-186 (S4b): a new command's head is read
        self.assertEqual(self.minimum('R1',files,head=heads,base={'AGENTS.md':AGENTS_TEXT}),0)
    def test_protected_region_body_change_stops(self):
        # AC2: a changed body inside the markers stops every no-packet Risk; the reason names the file and the name.
        head=AGENTS_TEXT.replace('- 小さく、確認可能な変更を優先する。','- 大きな変更でもよい。',1)
        for risk in ('R0','R1','R2'):
            with self.subTest(risk=risk):
                error=self.stops(risk,[('modified','AGENTS.md')],'AGENTS.md','印の範囲の本文が違う（safety）',head={'AGENTS.md':head},base={'AGENTS.md':AGENTS_TEXT})
                # Gated Amendment 2: the sync hint follows the R3 refusal (a base behind main shows main's R3 change).
                self.assertIn(ROUTE+'。'+SYNC_HINT,error)
        self.stops('R2',[('modified',WF)],WF,'（fail-closed）',SYNC_HINT,head={WF:WF_TEXT.replace('- Fail-closed:','- Fail-open:',1)},base={WF:WF_TEXT})
        # D-186 (S1): removing the start marker stops at the entrance (the marker line is no plain line), sync hint included;
        # the later check still names a broken marker without the sync hint (a broken marker is no sync matter).
        broken=AGENTS_TEXT.replace('<!-- protected:safety -->\n','',1)
        self.entry('AGENTS.md',broken,AGENTS_TEXT,'<!-- protected:safety -->',version='base')
        self.later('AGENTS.md',broken,'印の形か対が崩れた')
    def test_new_protected_regions_body_change_stops(self):
        # AC2 (Gated Amendment 2): the first plan review count, the Final Review count and the L3 section, one at a time.
        for name,old,new in (('plan-review-count','計画の review は独立の 2 本','計画の review は独立の 1 本'),
                             ('final-review-count','`workflow=true` = 2、','`workflow=true` = 1、'),
                             ('l3','Final Review はこの目視に代わらない。','Final Review はこの目視に代わる。')):
            with self.subTest(name=name):
                self.assertIn(old,region(WF_TEXT,name))
                self.stops('R1',[('modified',WF)],f'印の範囲の本文が違う（{name}）',head={WF:WF_TEXT.replace(old,new,1)},base={WF:WF_TEXT})
    def test_moved_approval_boundaries_stay_protected(self):
        # D-192 (D-185 S2, TD-1510): the approval boundaries moved out of AGENTS.md stay protected in their own defined
        # file. One short sentence per rule of A1..A9 (A6 twice: the comment and the record exception; A7i the path and
        # A7j the clause that keep this file out of the standing delegation), each from a line without a raw HTML start.
        path='docs/agent-guidance/approval-boundaries.md';text=(ROOT/path).read_text();body=region(text,'approval-boundaries')
        rules=('その範囲の確認と報告を許可する','一般的な「進めたい」は未解決 Human Gate の承認に読み替えない',
               '推奨は confirmed / candidate / precondition-dependent を区別する','Skill による停止は具体的な指示を引用し',
               '疲労は説明を短くする材料に限る','Coordinator が承認なしで書いてよい','その承認か PASS があるときだけ、その pointer を添えて書く',
               'PR の label・thread の状態・close といった外部への書込み','裁定権の所在が争点の場合は owner へ送る',
               'Coordinator が実行を代行できる','1 回の承認で Coordinator に任せられる','判定した同期を経た head の merge までを含み',
               '手元の記録（handoff）まで続ける','R4 の `r4` の承認は別に要る','内容が外れたら切れる',
               '目視の要る R0 は owner の目視を待つので委任しても終わらない','`docs/agent-guidance/approval-boundaries.md`',
               '入口の file・承認の境界の文書を変える PR','委任の範囲の正本はこの項目','店主への問いは GitHub の Issue に書かず',
               'owner に技術的な正しさの承認を求めず')
        for rule in rules:
            with self.subTest(rule=rule):
                self.assertIn(rule,body);self.assertEqual(text.count(rule),1)
                self.assertIsNone(g.RAW_HTML.search(next(line for line in text.split('\n') if rule in line)))
        # Each rule changed, and the file taken out of either delegation sentence alone, stop R0 and R1 inside the markers.
        heads=[text.replace(rule,'変えた文',1) for rule in rules]
        heads+=[text.replace('と承認の境界の文書（`docs/agent-guidance/approval-boundaries.md`）','',1),
                text.replace('入口の file・承認の境界の文書を変える PR','入口の file を変える PR',1)]
        for number,head in enumerate(heads):
            for risk in ('R0','R1'):
                with self.subTest(head=number,risk=risk):
                    self.assertNotEqual(head,text)
                    self.stops(risk,[('modified',path)],'印の範囲の本文が違う（approval-boundaries）',head={path:head},base={path:text})
        # D-186 (S1): a line moved past the end marker, the pair moved into AGENTS.md, or the pair removed; the later
        # checks see the same anomaly in base and head.
        line=next(line for line in text.split('\n') if line.startswith('- **GitHub への書込み**'))
        after=text.replace(line+'\n','',1).replace('<!-- /protected -->\n','<!-- /protected -->\n'+line+'\n',1)
        self.later(path,after,'印の対が節の本文全体を囲んでいない（approval-boundaries）')
        block=region(text,'approval-boundaries');agents=AGENTS_TEXT.replace('## Working Rules\n\n','## Working Rules\n\n'+block,1)
        self.stops('R1',[('modified',path),('modified','AGENTS.md')],ENTRY,SYNC_HINT,
                   head={path:text.replace(block,'',1),'AGENTS.md':agents},base={path:text,'AGENTS.md':AGENTS_TEXT})
        self.later('AGENTS.md',agents,'印が定義の file・節の外（approval-boundaries）')
        bare=text.replace('<!-- protected:approval-boundaries -->\n','',1).replace('<!-- /protected -->\n','',1)
        self.later(path,bare,'印が欠ける（approval-boundaries）')
        for risk in ('R0','R1','R2'):
            for files in ([('removed',path)],[('renamed','docs/agent-guidance/old.md',path)],[('renamed',path,'docs/agent-guidance/old.md')]):
                with self.subTest(risk=risk,files=files):self.stops(risk,files,'印を持つ file の削除・rename・追加')
        # Control (TD-1510): a plain line under the level-1 heading passes the helper. The two delegation sentences checked
        # above, not the helper, keep such a PR waiting for the owner's Ready and merge; if the helper stops it, change this.
        self.assertEqual(self.case('R1',[('modified',path)],head={path:plain_edit(text)},base={path:text})['blockers'],[])
    def test_approval_entry_stays_protected(self):
        # D-192 (D-185 S2): the list AGENTS.md keeps in Decision and Approval Boundaries is protected like the body it
        # points to. One short sentence per line of the list (the request scope and when to read the body included; the
        # PR line twice: the comment and the record exception).
        body=region(AGENTS_TEXT,'approval-entry')
        rules=('範囲内の手元の編集と相応の検証まで','Ready・merge は owner の承認を待つ','PR の label・thread の状態・close は owner の承認を待つ',
               'その承認か PASS があるときだけ書く','Codex の sandbox の設定の変更は owner が決める','受け入れるリスク・予算・優先順位',
               '実機でしか確かめられない挙動','承認の境界の文書を変える PR は','本文を先に読む場面')
        for rule in rules:
            with self.subTest(rule=rule):
                self.assertIn(rule,body);self.assertEqual(AGENTS_TEXT.count(rule),1)
                for risk in ('R0','R1'):
                    self.stops(risk,[('modified','AGENTS.md')],'印の範囲の本文が違う（approval-entry）',
                               head={'AGENTS.md':AGENTS_TEXT.replace(rule,'変えた文',1)},base={'AGENTS.md':AGENTS_TEXT})
    def test_defined_files_hold_every_protected_name(self):
        # AC2: each defined file in this checkout holds every name defined for it, in place, and reads unchanged.
        self.assertEqual(g.DEFINED,{'AGENTS.md',WF,'docs/AGENT_OPERATING_MANUAL.md','docs/agent-guidance/merge-evidence.md',
                                    'docs/agent-guidance/approval-boundaries.md'})
        for path in sorted(g.DEFINED):
            with self.subTest(path=path):
                text=(ROOT/path).read_text();found=g.regions(path,text)
                self.assertNotIsInstance(found,str,found)
                self.assertEqual(set(found[0]),{name for name,(file,_,_) in g.PROTECTED.items() if file==path})
                self.assertIsNone(g.protected_change(path,text,text))
    def test_protected_marker_missing_duplicate_unknown_stop(self):
        last='<!-- /protected -->\n'
        cases=[('end missing at the file end',AGENTS_TEXT[:AGENTS_TEXT.rindex(last)],'終わりの印が欠ける（npm-supply-chain）'),
               ('start missing',AGENTS_TEXT.replace('<!-- protected:safety -->\n','',1),'印の形か対が崩れた'),
               ('end missing mid-file',AGENTS_TEXT.replace(last+'\n## npm','\n## npm',1),'印の形か対が崩れた'),
               ('duplicate',AGENTS_TEXT.replace(last+'\n## npm',last+'<!-- protected:safety -->\n- x\n'+last+'\n## npm',1),'同じ名の印が 2 つ以上（safety）'),
               ('unknown name',AGENTS_TEXT.replace('## Session Start\n','## Session Start\n\n<!-- protected:made-up -->\n- x\n'+last,1),'定義に無い名の印（made-up）'),
               ('malformed',AGENTS_TEXT.replace('## Session Start\n','## Session Start\n\n<!-- protected:x-->\n',1),'印の形か対が崩れた')]
        for name,head,reason in cases:
            with self.subTest(case=name):
                # D-186 (S1): a marker line changed stops at the entrance; the later check sees the anomaly in both versions.
                error=self.stops('R1',[('modified','AGENTS.md')],SYNC_HINT,head={'AGENTS.md':head},base={'AGENTS.md':AGENTS_TEXT})
                self.assertIn('<!-- ',error);self.assertTrue(ENTRY in error or NOT_SIMPLE in error,error)
                self.assertIn(reason,g.protected_change('AGENTS.md',head,head))
                if name!='malformed':self.later('AGENTS.md',head,reason)
                else:self.assertIsNotNone(g.simple(head))  # `<!-- protected:x-->` is no one-line comment: not simple
    def test_protected_marker_moved_section_or_new_file_stops(self):
        # AC2: a region moved whole keeps its body, so only its place stops it (another section, another file).
        # D-186 (S1): each move changes marker or heading lines, so it stops at the entrance with the sync hint; the
        # later checks (place, missing, twin column, level-1 place) see the same anomaly in base and head.
        block=region(WF_TEXT,'fail-closed');without=WF_TEXT.replace(block,'',1)
        moved=without.replace('## Review Rules\n\n','## Review Rules\n\n'+block,1)
        self.stops('R1',[('modified',WF)],ENTRY,SYNC_HINT,head={WF:moved},base={WF:WF_TEXT})
        self.later(WF,moved,'印が定義の file・節の外（fail-closed）')
        self.stops('R1',[('modified',WF),('modified','docs/code_review.md')],ENTRY,
                   head={WF:without,'docs/code_review.md':'# review\n\n## Rules\n\n'+block},base={WF:WF_TEXT,'docs/code_review.md':'# review\n'})
        self.assertEqual(self.fetched('docs/code_review.md'),0)
        self.later(WF,without,'印が欠ける（fail-closed）',files=[('modified',WF),('modified','docs/code_review.md')])
        self.assertEqual(self.fetched('docs/code_review.md'),0)
        agents=AGENTS_TEXT.replace('## Working Rules\n\n','## Working Rules\n\n'+block,1)
        self.stops('R1',[('modified',WF),('modified','AGENTS.md')],'AGENTS.md の head',ENTRY,head={WF:without,'AGENTS.md':agents},base={WF:WF_TEXT,'AGENTS.md':AGENTS_TEXT})
        self.later('AGENTS.md',agents,'印が定義の file・節の外（fail-closed）')
        # Under a second heading of the same defined column, or below a second level-1 heading.
        twin=without+'\n## Workflow State\n\n以下は旧版の記録。\n\n'+block
        self.stops('R1',[('modified',WF)],ENTRY,SYNC_HINT,head={WF:twin},base={WF:WF_TEXT})
        self.later(WF,twin,'定義の見出しが 2 つ以上（## Workflow State）')
        top=AGENTS_TEXT.replace('## Safety\n','# 廃止した規則（参考。効力なし）\n\n## Safety\n',1)
        self.entry('AGENTS.md',top,AGENTS_TEXT,'# 廃止した規則（参考。効力なし）')
        self.later('AGENTS.md',top,'見出し 1 は最初の見出し 2 より前に 1 つだけ')
    def test_level_one_heading_moved_stops(self):
        # AC4 (from test_heading_form_stops): moving the level-1 heading changes heading lines (entrance); the later
        # check still finds it below a level-2 heading when base and head both carry it there. The heading forms the
        # removed branches stopped are cases of test_defined_file_changed_lines_must_be_plain and _not_simple_stops.
        moved=AGENTS_TEXT.replace('# AGENTS.md\n','',1).replace('## Safety\n','# AGENTS.md\n\n## Safety\n',1)
        self.assertNotEqual(moved,AGENTS_TEXT)
        self.stops('R1',[('modified','AGENTS.md')],ENTRY,SYNC_HINT,head={'AGENTS.md':moved},base={'AGENTS.md':AGENTS_TEXT})
        self.later('AGENTS.md',moved,'見出し 1 は最初の見出し 2 より前に 1 つだけ（# AGENTS.md）')
    def test_section_marker_leading_or_trailing_line_stops(self):
        # AC2: a section name's pair must wrap the whole body of its heading, blank lines aside.
        for name,head,label in (('leading',AGENTS_TEXT.replace('## Safety\n\n','## Safety\n\n前の行。\n\n',1),'safety'),
                                ('trailing',AGENTS_TEXT.replace('<!-- /protected -->\n\n## npm','<!-- /protected -->\n\n後ろの行。\n\n## npm',1),'safety'),
                                ('trailing at the file end',AGENTS_TEXT+'\n後ろの行。\n','npm-supply-chain'),
                                ('trailing after ## L3',WF_TEXT.replace('<!-- /protected -->\n\n## Subagent Budget','<!-- /protected -->\n\n後ろの行。\n\n## Subagent Budget',1),'l3')):
            with self.subTest(case=name):
                path,text=(WF,WF_TEXT) if label=='l3' else ('AGENTS.md',AGENTS_TEXT)
                self.assertNotEqual(head,text)
                self.stops('R1',[('modified',path)],f'印の対が節の本文全体を囲んでいない（{label}）',head={path:head},base={path:text})
        # D-186 (S1): a trailing heading stops at the entrance; the later check sees it in both versions.
        trailing=AGENTS_TEXT.replace('<!-- /protected -->\n\n## npm','<!-- /protected -->\n\n### 補足\n\n## npm',1)
        self.entry('AGENTS.md',trailing,AGENTS_TEXT,'### 補足')
        self.later('AGENTS.md',trailing,'印の対が節の本文全体を囲んでいない（safety）')
        # Control: a plain sentence in a section with no section name passes (a heading there is AC1's stop).
        head=AGENTS_TEXT.replace('## Memory Model\n','## Memory Model\n\n補足の文。\n',1)
        self.assertEqual(self.case('R1',[('modified','AGENTS.md')],head={'AGENTS.md':head},base={'AGENTS.md':AGENTS_TEXT})['blockers'],[])
    def test_item_marker_outside_text_same_section_passes(self):
        # AC2 control: plain text added next to an item's markers, in the same section, passes R1.
        stop=region(WF_TEXT,'stop-cases')
        self.assertEqual(self.case('R1',[('modified',WF)],head={WF:WF_TEXT.replace(stop,stop+'- 足した項目。\n',1)},base={WF:WF_TEXT})['blockers'],[])
        tests=region(AGENTS_TEXT,'no-weakening-tests')
        head=AGENTS_TEXT.replace(tests,tests+'- 足した項目。\n',1)
        self.assertEqual(self.case('R1',[('modified','AGENTS.md')],head={'AGENTS.md':head},base={'AGENTS.md':AGENTS_TEXT})['blockers'],[])
    def test_marker_scan_reads_only_defined_files(self):
        # AC2 control (Gated Amendment 1): files that are not defined files are never read, whatever they hold.
        old='docs/plans/2026-09-13-other.md';archive='docs/archive/plans/2026-09-13-other.md'
        files=[('added','docs/notes.md'),('modified','docs/legacy.md'),('renamed',archive,old)]
        result=self.case('R1',files,head={'docs/notes.md':'## Safety\n\n<!-- protected:safety -->\n- x\n<!-- protected:made-up -->\n'},
                         raw={'docs/legacy.md':base64.b64encode('在庫'.encode('cp932')).decode()})
        self.assertEqual(result['blockers'],[])
        for path in ('docs/notes.md','docs/legacy.md',archive,'AGENTS.md',WF):
            self.assertEqual(self.fetched(path),0,path)
    def test_defined_file_fetch_failure_is_input_error(self):
        # AC2: a fetch failure is an input error with <path>@<ref> and the retry hint, never the R3 refusal;
        # the head tree comes first, so its failure or truncation reads no defined file.
        files=[('modified','AGENTS.md')];texts=dict(head={'AGENTS.md':AGENTS_TEXT})
        for name,state,where in (('defined file',dict(http_error_path='/contents/AGENTS.md'),'AGENTS.md@'),
                                 # The contents API's success shape: an object with a base64 text that decodes.
                                 ('defined file as a list',dict(shape={'AGENTS.md':[]}),'AGENTS.md@'),
                                 ('defined file without content',dict(shape={'AGENTS.md':{'encoding':'base64'}}),'AGENTS.md@'),
                                 ('defined file with broken base64',dict(raw={'AGENTS.md':'@@@'}),'AGENTS.md@'),
                                 ('tree',dict(http_error_path='/git/trees/'),'head の git tree@'),
                                 ('truncated tree',dict(tree=dict(truncated=True,tree=[dict(path='AGENTS.md',mode='100644',type='blob')])),'truncated')):
            with self.subTest(case=name):
                error=self.case('R1',files,expected=2,**texts,**state)
                for text in (where,RETRY):self.assertIn(text,error)
                self.assertNotIn(ROUTE,error)
                if 'tree' in name:
                    self.assertIn('head の git tree@'+self.head,error);self.assertEqual(self.fetched('AGENTS.md'),0)
                self.load()
                for key in ('http_error_path','tree','shape','raw'):self.state.pop(key,None)
                self.save()
    def test_protected_file_deleted_or_renamed_stops(self):
        # AC2: a defined file deleted or renamed stops before its body is read.
        for risk in ('R0','R1','R2'):
            for files in ([('removed','AGENTS.md')],[('renamed','docs/OLD.md',WF)],[('renamed',WF,'docs/OLD.md')]):
                with self.subTest(risk=risk,files=files):
                    self.stops(risk,files,'印を持つ file の削除・rename・追加')
                    self.assertEqual(self.fetched('AGENTS.md')+self.fetched(WF),0)
    def test_defined_file_symlink_stops(self):
        # AC2: the head tree's mode decides; a symlink with the same text stops before the contents API is read.
        for mode in ('120000','100755'):
            with self.subTest(mode=mode):
                tree=dict(truncated=False,tree=[dict(path='AGENTS.md',mode=mode,type='blob')])
                self.stops('R1',[('modified','AGENTS.md')],'普通の file（mode 100644）でない AGENTS.md',head={'AGENTS.md':AGENTS_TEXT},tree=tree)
                self.assertEqual(self.fetched('AGENTS.md'),0)
    def test_case_only_variant_of_protected_path_stops(self):
        # AC2: an added path, or one of its parent directories, that differs from another head path only in case stops.
        known=[WF,'.claude/agents/reviewer.md']
        # D-186 (S4): `.Claude/agents/x.md` is now a protected path in any case (test_nested_agent_config_paths_are_protected).
        for added in ('docs/dev_workflow.md','docs/dev_workflow.md/notes.md','DOCS/notes.md'):
            with self.subTest(added=added):
                tree=dict(truncated=False,tree=[dict(path=p,mode='100644',type='blob') for p in known+[added]])
                self.stops('R1',[('added',added)],'大文字小文字だけ違う path を足す '+added,tree=tree)
        for status in ('renamed','copied'):  # the new path of a rename or a copy, too
            with self.subTest(status=status):
                tree=dict(truncated=False,tree=[dict(path=p,mode='100644',type='blob') for p in known+['docs/dev_workflow.md']])
                self.stops('R1',[(status,'docs/dev_workflow.md','docs/old.md')],'大文字小文字だけ違う path を足す docs/dev_workflow.md',tree=tree)
        tree=dict(truncated=False,tree=[dict(path=p,mode='100644',type='blob') for p in known+['docs/new-note.md']])
        self.assertEqual(self.case('R1',[('added','docs/new-note.md')],tree=tree)['blockers'],[])
    def test_protected_paths_stop_no_packet_route(self):
        # AC2: protected paths (both sides of a rename) stop R0..R2 and are named in the reason.
        paths=('scripts/pr-gate.py','.github/workflows/ci.yml','scripts/ci/classify-changes.sh','scripts/ci/check-required-jobs.sh',
               '.github/merge-gate-ruleset.json','scripts/check-env-safety.sh','scripts/check-workflow-git.sh','scripts/plan-approve.sh',
               '.claude/agents/reviewer.md','.claude/hooks/x.sh','.claude/settings.json','.codex/bin/read-safe-file.sh',
               'docs/AGENTS.override.md','AGENTS.OVERRIDE.md','src/agents.override.md')
        for risk in ('R0','R1','R2'):
            for path in paths:
                with self.subTest(risk=risk,path=path):self.stops(risk,[('modified',path)],'保護の path の変更 '+path)
            for old,new in (('scripts/pr-gate.py','scripts/tests/gate_old.py'),('scripts/tests/gate_new.py','scripts/pr-gate.py')):
                with self.subTest(risk=risk,rename=(old,new)):self.stops(risk,[('renamed',new,old)],'scripts/pr-gate.py')
    def test_path_must_read_as_one_line(self):
        # AC5 (D-185 S2, D-186 S2): a changed path (either side of a rename) that splits into lines stops in classify, on
        # every route, as a verdict (exit 1) that names the fix whatever the route.
        fix='path の名を 1 行で読める名に直す'
        cases=(([('added','.claude/rules/a\nb.md')],'.claude/rules/a\nb.md'),([('added','docs/a\rb.md')],'docs/a\rb.md'),
               ([('added','docs/a\u2028b.md')],'docs/a\u2028b.md'),([('renamed','docs/new.md','docs/old\nname.md')],'docs/old\nname.md'))
        for risk in ('R0','R1','R2'):
            for files,bad in cases:
                with self.subTest(risk=risk,path=bad):self.stops(risk,files,'1 行として読めない path '+repr(bad),route=fix)
        self.assertEqual(self.case('R1',[('added','docs/a b.md')])['blockers'],[])
        # The packet route.
        packet,_=CLI.configure_packet(self)
        for files,bad in cases:
            with self.subTest(route='packet',path=bad):
                self.load();self.state['files']=[dict(zip(('status','filename','previous_filename'),f)) for f in files]+[dict(filename=packet,status='added')]
                self.save();error=self.run_cli('status','--packet',packet,expected=1)
                for text in ('1 行として読めない path '+repr(bad),fix):self.assertIn(text,error)
                self.assertNotIn(ROUTE,error)
    def test_nested_instruction_files_are_protected_paths(self):
        # AC2 (Gated Amendment 2, TD-1123 / TD-1124): instruction files below the root, the root CLAUDE.local.md,
        # every .claude/rules/ file and the .claude / .claude/rules a symlink may stand for, in any case.
        files=[('added','src/AGENTS.md'),('modified','docs/CLAUDE.md'),('added','docs/claude.local.md'),('added','CLAUDE.local.md'),
               ('added','.claude/CLAUDE.md'),('modified','.claude/rules/x.md'),('added','src/.claude/rules/y.md'),
               ('added','docs/review/.CLAUDE/RuLeS/team/guide.md')]
        links=[('added','docs/.claude/rules'),('added','docs/.claude')]
        tree=dict(truncated=False,tree=[dict(path=f[1],mode='100644',type='blob') for f in files]+[dict(path=f[1],mode='120000',type='blob') for f in links])
        for risk in ('R0','R1','R2'):
            for item in files+links:
                with self.subTest(risk=risk,path=item[1]):self.stops(risk,[item],'保護の path の変更 '+item[1],tree=tree)
        # Controls: the root CLAUDE.md (an entry file, owner's Ready) and a plain document are no protected path.
        for path in ('CLAUDE.md','docs/notes.md'):
            with self.subTest(control=path):self.assertEqual(self.case('R1',[('modified',path)])['blockers'],[])
    def test_r2_check_code_passes_with_minimum_one(self):
        # AC3: check code outside the protected paths passes R2 with one review.
        for path in ('scripts/doc-consistency-check.sh','scripts/tests/x.test.py','.agents/skills/x/run.sh'):
            with self.subTest(path=path):self.assertEqual(self.minimum('R2',[('modified',path)]),1)
    def test_r1_check_code_still_stops(self):
        # AC3: the same check code on R0/R1 goes to R2.
        for risk in ('R0','R1'):
            with self.subTest(risk=risk):
                self.stops(risk,[('modified','scripts/doc-consistency-check.sh'),('modified','docs/ci.md')],
                           '（workflow かつ rust）scripts/doc-consistency-check.sh。',route='R2 で出す')
        # Each path is judged alone: a rule doc next to a Rust file is no check code (nor is the pair).
        self.assertEqual(self.case('R1',[('modified','docs/ci.md'),('modified','src-tauri/src/biz/x.rs')])['blockers'],[])
    def test_r1_non_markdown_workflow_path_stops(self):
        # AC3: a workflow path that is not .md goes to R2; its .md neighbour stays on R1.
        for risk in ('R0','R1'):
            with self.subTest(risk=risk):self.stops(risk,[('added','.agents/skills/x/run.sh')],'.md でない',route='R2 で出す')
        # D-186 (S4b): the new SKILL.md's head is read; a plain head passes.
        skill={'.agents/skills/x/SKILL.md':'---\nname: x\ndescription: x\n---\n本文。\n'}
        self.assertEqual(self.case('R1',[('added','.agents/skills/x/SKILL.md')],head=skill)['blockers'],[])
    def test_r2_dev_workflow_inside_protected_stops_outside_passes(self):
        # AC4 (replaces the R2 refusal of docs/DEV_WORKFLOW.md by file name): inside the markers stops, outside passes with one review.
        # D-186 (S1): line 107 holds `<packet>`, a raw HTML start, so it stops at the entrance; the later check is shown
        # on line 108 inside the same markers, a plain sentence.
        inside=WF_TEXT.replace('`bash scripts/plan-approve.sh <packet>','`bash scripts/plan-approve.sh --skip <packet>',1)
        self.assertNotEqual(inside,WF_TEXT)
        line=next(l for l in WF_TEXT.split('\n') if 'plan-approve.sh <packet> <reviewer' in l)
        self.entry(WF,inside,WF_TEXT,line,version='base',risk='R2')  # a rewritten line: its removed side comes first
        later=WF_TEXT.replace('SHA は 40 桁の小文字 hex だけ、重複を拒む。','SHA は短縮でもよい。',1)
        self.assertNotEqual(later,WF_TEXT)
        self.stops('R2',[('modified',WF)],'印の範囲の本文が違う（plan-fixing）',SYNC_HINT,head={WF:later},base={WF:WF_TEXT})
        outside=WF_TEXT.replace('## Done Definition\n\n','## Done Definition\n\n- 足した項目。\n',1)
        self.assertEqual(self.minimum('R2',[('modified',WF)],head={WF:outside},base={WF:WF_TEXT}),1)
    def s1_stop(self,risk,path,base,head,line,version='head',simple=False,number=None):
        """D-186 (S1): a changed defined file stops with the version, line number and text, plain forms, R3 and sync."""
        error=self.stops(risk,[('modified',path)],SYNC_HINT,head={path:head},base={path:base})
        number=number or (head if version=='head' else base).split('\n').index(line)+1
        self.assertIn(f'{path} の {version} の{"版の" if simple else ""} {number} 行目 {line!r} '
                      f'{NOT_SIMPLE if simple else ENTRY}',error)
        self.assertIn('普通の文・表の行・list の項目・空行',error)
        return error
    def test_defined_file_changed_lines_must_be_plain(self):
        # AC1 (D-186 S1): each block start of the S1 table, list markers before it included, raw HTML starts, link
        # reference definitions, format characters and comment ends, added before `## Memory Model` of AGENTS.md
        # (outside every marker), stop R0, R1 and R2 at the entrance. (case, inserted text, first line out, not simple)
        at='## Memory Model\n'
        cases=(('ATX heading','## 補足',None),('parent heading twin','## Working Rules',None),
               ('setext = (from test_heading_form_stops)','廃止した規則\n===','==='),
               ('setext -','廃止した規則\n---','---'),('closing #s','## 補足 ##',None),
               ('indented heading 1',' ## 補足',None),('indented heading 3','   ## 補足',None),
               ('bare #','#',None),('# and tab','#\t補足',None),
               ('HTML block','<div>',None),('fence','```\nx\n```','```'),('tilde fence','~~~\nx\n~~~','~~~'),
               ('---','---',None),('===','===',None),('-','-',None),('+','+',None),('2.','2.',None),
               ('- # x','- # x',None),('-  # x','-  # x',None),('- tab # x','- \t# x',None),
               ('1.   ## x','1.   ## x',None),('-   fence','-   ```',None),('-  div','-  <div>',None),
               ('tab indent','\tx',None),('4-space indent','    x',None),
               ('link reference','[x]: y',None),('footnote','[^x]: y',None),
               ('two-line label','[label\ncontinued]: /new','continued]: /new'),('escaped ] label','[a\\]b]: y',None),
               ('list code (5 spaces)','-     x',None),('U+2028','a\u2028b',None),('U+200B first','\u200bx',None),
               ('comment open','文 <!-- x',None),('comment close','文 --> x',None),
               ('1. ---','1. ---',None),('+ ***','+ ***',None),('- - -','- - -',None),('- ===','- ===',None),
               ('body -','-x',None),('body _','_x',None),('body =','=x',None),('body >','> x',None),
               ('body ~','~x',None),('body <','<x',None),('body #','#x',None),('one *','*x',None),
               ('1.','1.',None),('- 1.','- 1.',None),('1.  x','1.  x',None),
               ('details mid-line','文 <details>',None),('closing details','文 </details>',None),
               ('tag in a code span','文 `<sup>`',None),('placeholder in a plain line','文 `<packet>`',None))
        for name,text,line in cases:
            head=AGENTS_TEXT.replace(at,text+'\n\n'+at,1)
            number=AGENTS_TEXT[:AGENTS_TEXT.index(at)].count('\n')+text.split('\n').index(line or text)+1
            for risk in ('R0','R1','R2'):
                with self.subTest(case=name,risk=risk):
                    self.s1_stop(risk,'AGENTS.md',AGENTS_TEXT,head,line or text,simple=g.simple(head) is not None,number=number)
        # Rewriting or removing a heading line (a defined heading's name included), each version named.
        for name,head,line,version in (('heading rewritten',AGENTS_TEXT.replace(at,'## Memory Model（改）\n',1),at[:-1],'base'),
                                       ('heading removed',AGENTS_TEXT.replace(at,'',1),at[:-1],'base'),
                                       ('defined heading renamed',AGENTS_TEXT.replace('## Safety\n','## 安全\n',1),'## Safety','base')):
            for risk in ('R0','R1','R2'):
                with self.subTest(case=name,risk=risk):self.s1_stop(risk,'AGENTS.md',AGENTS_TEXT,head,line,version=version)
    def test_known_markdown_bypasses_stop(self):
        # AC1 (D-186 S1): the bypasses PR #336's rulings (issuecomment-7485383760, 7486408356) and PR #337's plan reviews
        # named, one at a time; most leave every marker check passing (protected_change is None) yet move a section.
        safety='## Safety\n';rules='## Review Rules\n'
        region_end=AGENTS_TEXT.index('<!-- /protected -->\n',AGENTS_TEXT.index(safety))
        cases=(('HTML h1 (Sol P2-1)','AGENTS.md',AGENTS_TEXT.replace(safety,'<h1>旧規則</h1>\n\n'+safety,1)),
               ('fence opened before a heading (Sol P2-1, Fable)','AGENTS.md',AGENTS_TEXT.replace(safety,'```text\n'+safety,1)),
               ('multi-line comment (Sol P2-1)','AGENTS.md',AGENTS_TEXT.replace(safety,'<!--\n'+safety,1)),
               ('emphasis twin (Sol P2-2)',WF,WF_TEXT+'\n## **Review Rules**\n\n文。\n'),
               ('entity twin (Sol P2-2)',WF,WF_TEXT+'\n## Review&#32;Rules\n\n文。\n'),
               ('full-width space line (Fable)','AGENTS.md',AGENTS_TEXT.replace(safety,'\u3000\n'+safety,1)),
               ('unclosed comment (Fable)','AGENTS.md',AGENTS_TEXT.replace(safety,'文 <!--\n\n'+safety,1)),
               ('div (Fable)','AGENTS.md',AGENTS_TEXT.replace(safety,'<div>\n\n'+safety,1)),
               ('fence indented by one space (Fable)','AGENTS.md',AGENTS_TEXT.replace(safety,' ```\n'+safety,1)),
               ('heading renamed (Fable, broad redo)',WF,WF_TEXT.replace(rules,'## Review Rules（参考）\n',1)),
               ('parent heading twin (Fable, broad redo)',WF,WF_TEXT.replace(rules,'## Workflow State\n\n'+rules,1)),
               ('setext underline','AGENTS.md',AGENTS_TEXT.replace(safety,'廃止した規則\n===\n\n'+safety,1)),
               ('closing #s twin',WF,WF_TEXT.replace(rules,'## Review Rules ##\n\n- x\n\n'+rules,1)),
               ('details around a heading (#337 round 1)','AGENTS.md',
                AGENTS_TEXT[:region_end].replace(safety,'文 <details>\n\n'+safety,1)+'<!-- /protected -->\n\n文 </details>\n'
                +AGENTS_TEXT[region_end+len('<!-- /protected -->\n'):]))
        for name,path,head in cases:
            base=AGENTS_TEXT if path=='AGENTS.md' else WF_TEXT
            with self.subTest(case=name):
                self.assertNotEqual(head,base)
                error=self.stops('R1',[('modified',path)],SYNC_HINT,head={path:head},base={path:base})
                self.assertTrue(ENTRY in error or NOT_SIMPLE in error,error)
        # Unchanged lines that read differently after an edit: a tag in a code span (#337 round 2), comments the HTML
        # reader closes mid-line (#337 round 3), held in both versions while one sentence changes.
        for name,line in (('tag in a code span','文 `<sup>` と `x'),('comment closed by <!-->','<!--> VISIBLE -->'),
                          ('comment closed by --!>','<!-- note --!> VISIBLE -->')):
            with self.subTest(case=name):
                text=AGENTS_TEXT.replace(safety,line+'\n\n'+safety,1)
                self.s1_stop('R1','AGENTS.md',text,plain_edit(text),line,version='base',simple=True)
    def test_defined_file_plain_changes_pass(self):
        # AC2 (D-186 S1): outside the markers, plain sentences, table rows (the delimiter row included), list items (nested
        # by 2..3), `**`, a code span, a link, `(` and blank lines may be added, removed or rewritten on R1.
        at='## Working Rules\n';intro=AGENTS_TEXT.split('\n')[2]
        self.assertTrue(intro.startswith('Inventory-system は'),intro)
        added='\n'.join(('足した文。','| 列 | 値 |','|---|---|','| a | 1 |','- 項目','  - 入れ子','   - 入れ子 3','1. 番号',
                          '- 1) 番号の項目','**強調** の文','`code` の文','[link](x) の文','(括弧) の文','２つ目','',''))
        for name,head in (('added',AGENTS_TEXT.replace(at,added+'\n'+at,1)),
                          ('rewritten',AGENTS_TEXT.replace(intro,'Inventory-system は単店舗の在庫管理アプリ。',1)),
                          ('removed',AGENTS_TEXT.replace(intro+'\n','',1)),('blank lines',AGENTS_TEXT.replace(at,'\n\n'+at,1))):
            with self.subTest(case=name):
                self.assertNotEqual(head,AGENTS_TEXT)
                self.assertEqual(self.case('R1',[('modified','AGENTS.md')],head={'AGENTS.md':head},base={'AGENTS.md':AGENTS_TEXT})['blockers'],[])
        # Final round 1: a line like a defined heading inside a fence of both versions counts as no heading.
        text=AGENTS_TEXT.replace(at,'```\n## Safety\n```\n\n'+at,1)
        self.assertEqual(self.case('R1',[('modified','AGENTS.md')],head={'AGENTS.md':plain_edit(text)},base={'AGENTS.md':text})['blockers'],[])
        # A full-width space line is outside the simple form.
        self.s1_stop('R1','AGENTS.md',AGENTS_TEXT,AGENTS_TEXT.replace(at,'\u3000\n'+at,1),'\u3000',simple=True)
    def test_defined_files_on_main_are_simple(self):
        # AC2 (D-186 S1): the defined files of this checkout are in the simple form, so plain edits pass them.
        for path in sorted(g.DEFINED):
            with self.subTest(path=path):
                text=(ROOT/path).read_bytes().decode('utf-8')  # Final round 1: read_text would turn CRLF into LF
                self.assertIsNone(g.simple(text))
                self.assertIsNone(g.plain_change(text,plain_edit(text)))
    def test_defined_file_not_simple_stops(self):
        # AC3 (D-186 S1): an unchanged line outside the simple form stops a change of blank lines only, named in base.
        at='## Memory Model\n'
        cases=(('setext underline','廃止した規則\n===','==='),('HTML block','<div>\n文\n</div>','<div>'),
               ('indented code','    code','    code'),('link reference','[x]: /y','[x]: /y'),
               ('long close in a fence','```\n````\n```','````'),('info backticks in a fence','```\n```text\n```','```text'),
               ('indented close in a fence','```\n   ```\n```','   ```'),('unclosed fence','```text\nx','```text'),
               ('CR','文\r文','文\r文'),('U+2028','文\u2028文','文\u2028文'),('U+3000','文\u3000文','文\u3000文'),
               ('U+200B','文\u200b文','文\u200b文'),('tag outside the placeholders','文 `<sup>`','文 `<sup>`'),
               ('fence with a spaced info','```a b\nx\n```','```a b'),
               ('Codex round 1 sequence','```text\n````\n<div>\n文\n\n```','````'),
               ('closing # then a space (Final round 1)','## 補足 ## ','## 補足 ## '),('bare closing # then a space','## # ','## # '))
        for name,text,line in cases:
            with self.subTest(case=name):
                base=AGENTS_TEXT.replace(at,text+'\n\n'+at,1)
                head=base.replace('\n## Session Start','\n\n## Session Start',1)
                self.s1_stop('R1','AGENTS.md',base,head,line,version='base',simple=True)
        # Only base out of the form (closure round 3): base has U+2028 before a heading, head turns it into a LF.
        base=AGENTS_TEXT.replace('\n## Safety\n','\u2028## Safety\n',1)
        self.s1_stop('R1','AGENTS.md',base,AGENTS_TEXT,next(l for l in base.split('\n') if '\u2028' in l),version='base',simple=True)
        # Head only.
        self.s1_stop('R1','AGENTS.md',AGENTS_TEXT,AGENTS_TEXT.replace(at,'<div>\n\n'+at,1),'<div>',simple=True)
        # Final round 1: simple and regions read one heading per line; trailing spaces alone keep a heading in the form.
        text=AGENTS_TEXT.replace(at,'## 補足  \n\n'+at,1)
        self.assertEqual(self.case('R1',[('modified','AGENTS.md')],head={'AGENTS.md':plain_edit(text)},base={'AGENTS.md':text})['blockers'],[])
    def test_r3_stop_comes_before_r2_stop(self):
        # AC6 (D-186 S3): on R1 a protected change and check code together name the R3 stop first.
        head=AGENTS_TEXT.replace('- 小さく、確認可能な変更を優先する。','- 大きな変更でもよい。',1)
        error=self.stops('R1',[('modified','scripts/doc-consistency-check.sh'),('modified','AGENTS.md')],'印の範囲の本文が違う（safety）',
                         head={'AGENTS.md':head},base={'AGENTS.md':AGENTS_TEXT})
        self.assertNotIn('R2 で出す',error)
        skill='.agents/skills/x/SKILL.md'
        error=self.stops('R1',[('modified','scripts/doc-consistency-check.sh'),('modified',skill)],'頭が base と違う',
                         head={skill:'---\nname: y\n---\n'},base={skill:'---\nname: x\n---\n'})
        self.assertNotIn('R2 で出す',error)
    def test_nested_agent_config_paths_are_protected(self):
        # AC7 (D-186 S4): settings, agents, hooks and .codex below any directory, the path itself and below, any case.
        paths=('docs/.claude/settings.json','docs/.claude/settings.local.json','docs/.claude/agents/x.md','docs/.claude/hooks/x.sh',
               'docs/.codex/config.toml','src/.CODEX/rules/x.rules','.Claude/agents/x.md','.claude/settings.local.json')
        links=('docs/.claude/agents','docs/.claude/hooks','docs/.codex')
        tree=dict(truncated=False,tree=[dict(path=p,mode='100644',type='blob') for p in paths]+[dict(path=p,mode='120000',type='blob') for p in links])
        for risk in ('R0','R1','R2'):
            for path in paths+links:
                for status in ('added','modified'):
                    with self.subTest(risk=risk,path=path,status=status):self.stops(risk,[(status,path)],'保護の path の変更 '+path,tree=tree)
        # Controls: a skills file without a head, a plain note and the root .codex/README.md are no protected path.
        for path in ('docs/.claude/skills/x/SKILL.md','docs/codex-notes.md','.codex/README.md'):
            with self.subTest(control=path):
                self.assertEqual(self.case('R1',[('added',path)],head={path:'本文。\n'})['blockers'],[])
    def test_skill_frontmatter_changes_stop(self):
        # AC8 (D-186 S4b): on the no-packet route, a changed head of a skill or command file, a new head outside
        # name/description/version one-line values, unclear bounds, and symlinks or gitlinks anywhere stop.
        plain='---\nname: x\ndescription: 説明\n---\n本文。\n'
        for path in ('.agents/skills/x/SKILL.md','docs/.claude/skills/y/skill.md','.claude/commands/z.md'):
            for name,base,head,why in (('one character',plain,plain.replace('説明','説朙'),'頭が base と違う'),
                                       ('hooks added',plain,plain.replace('---\n本文','hooks:\n  PreToolUse: []\n---\n本文'),'頭が base と違う'),
                                       ('allowed-tools added',plain,plain.replace('---\n本文','allowed-tools: Bash\n---\n本文'),'頭が base と違う'),
                                       ('head added','本文。\n',plain,'頭が base と違う'),('head removed',plain,'本文。\n','頭が base と違う'),
                                       ('base unclear','---\nname: x\n',plain,'頭の区切りが曖昧')):
                for risk in ('R0','R1','R2'):
                    with self.subTest(path=path,case=name,risk=risk):
                        error=self.stops(risk,[('modified',path)],path,why,head={path:head},base={path:base})
                        # Final round 1: base and head compared, so a base behind main may show main's change.
                        (self.assertIn if why=='頭が base と違う' else self.assertNotIn)(SYNC_HINT,error)
            for name,head,why in (('hooks','---\nname: x\nhooks: {}\n---\n','頭に許さない行'),
                                  ('allowed-tools','---\nallowed-tools: Bash\n---\n','頭に許さない行'),
                                  ('indented line','---\nname: x\n  description: y\n---\n','頭に許さない行'),
                                  ('block scalar','---\ndescription: |\n  hooks: x\n---\n','頭に許さない行'),
                                  ('block scalar after two spaces','---\ndescription:  |\n---\n','頭に許さない行'),
                                  ('BOM','\ufeff---\nname: x\n---\n','頭の区切りが曖昧'),
                                  ('opening with a space','--- \nname: x\n---\n','頭の区切りが曖昧'),
                                  ('no close','---\nname: x\n本文。\n','頭の区切りが曖昧'),
                                  ('--- in a value','---\ndescription: Plain---text\nversion: 1\n---\n','頭の区切りが曖昧'),
                                  ('indented --- first','---\nname: x\n  ---\n---\n','頭の区切りが曖昧'),
                                  ('lone CR in a value','---\ndescription: x\rversion: 1\n---\n','頭に許さない行'),
                                  ('CRLF','---\r\nname: x\r\n---\r\n','頭の区切りが曖昧')):
                with self.subTest(path=path,case=name):self.stops('R1',[('added',path)],path,why,head={path:head})
        # Final round 1: below .claude/commands/ and ending in .md, directly or in a child directory, an empty stem included.
        for path in ('.claude/commands/.md','.claude/commands/topic/.md','docs/n/.Claude/Commands/x.MD'):
            with self.subTest(command=path):self.stops('R1',[('added',path)],path,'頭に許さない行',head={path:'---\nhooks: {}\n---\n'})
        # A plain document copied or renamed into .claude/commands/ is a new file: its head is read.
        doc='---\ntitle: x\n---\n本文。\n'
        for status in ('copied','renamed'):
            with self.subTest(status=status):
                self.stops('R1',[(status,'.claude/commands/doc.md','docs/doc.md')],'頭に許さない行',head={'.claude/commands/doc.md':doc})
        # Symlinks (120000) and gitlinks (160000) anywhere: a SKILL.md, a skill directory, the search directories, their parents.
        for path,mode,status in (('.agents/skills/x/SKILL.md','120000','added'),('.claude/skills/x','120000','added'),
                                 ('.claude/skills/x','120000','modified'),('docs/.claude/skills','120000','added'),
                                 ('.agents/skills','120000','added'),('docs/.claude/commands','120000','added'),
                                 ('docs/.agents','120000','added'),('docs/x','120000','modified'),('docs/sub','160000','added'),
                                 ('.agents/skills/sub','160000','modified')):
            with self.subTest(path=path,mode=mode,status=status):
                tree=dict(truncated=False,tree=[dict(path=path,mode=mode,type='blob')])
                self.stops('R1',[(status,path)],'普通の file（mode 100644・100755）でない '+path,tree=tree)
        self.stops('R1',[('renamed','docs/y','docs/x')],'普通の file（mode 100644・100755）でない docs/y',
                   tree=dict(truncated=False,tree=[dict(path='docs/y',mode='120000',type='blob')]))
        # Final round 1: the positive form; a changed path the head tree lacks or holds in another mode stops too.
        for name,tree in (('no entry',[]),('a tree','040000')):
            with self.subTest(mode=name):
                entries=[dict(path='docs/new.md',mode=tree,type='tree')] if tree else []
                self.stops('R1',[('added','docs/new.md')],'普通の file（mode 100644・100755）でない docs/new.md',
                           head={'docs/new.md':'本文。\n'},tree=dict(truncated=False,tree=entries))
        # Final closure round 2: a file renamed into a directory of its own name leaves no file at the old path.
        tree=dict(truncated=False,tree=[dict(path='docs/guide',mode='040000',type='tree'),
                                        dict(path='docs/guide/index.md',mode='100644',type='blob')])
        for risk in ('R0','R1','R2'):
            with self.subTest(risk=risk,case='renamed into a directory of the old name'):
                self.assertEqual(self.minimum(risk,[('renamed','docs/guide/index.md','docs/guide')],tree=tree),1 if risk=='R2' else 0)
        self.stops('R1',[('added','docs/.claude')],'保護の path の変更 docs/.claude',
                   tree=dict(truncated=False,tree=[dict(path='docs/.claude',mode='120000',type='blob')]))
    def test_skill_body_and_plain_new_skill_pass(self):
        # AC8 controls (D-186 S4b): body edits, a plain new head, no head, and an executable regular file pass.
        plain='---\nname: x\ndescription: 説明\nversion: 1\n---\n本文。\n'
        target='.agents/skills/x/SKILL.md'
        # The edit reaches the file the existing .claude/skills/x symlink points at; the symlink is not changed.
        tree=dict(truncated=False,tree=[dict(path=target,mode='100755',type='blob'),dict(path='.claude/skills/x',mode='120000',type='blob')])
        for risk in ('R0','R1','R2'):
            with self.subTest(risk=risk):
                self.assertEqual(self.minimum(risk,[('modified',target)],head={target:plain+'足した本文。\n'},base={target:plain},tree=tree),
                                 1 if risk=='R2' else 0)
        for name,head in (('plain head',plain),('no head','本文だけ。\n'),('empty head','---\n---\n本文。\n')):
            for path in ('docs/.claude/skills/y/skill.md','.claude/commands/z.md'):
                with self.subTest(case=name,path=path):
                    self.assertEqual(self.case('R1',[('added',path)],head={path:head})['blockers'],[])

# D-145: synthetic packets for the rebuild (Matrix docs/plans/test-matrices/2026-10-28-process-rebuild.md).
PKT='docs/plans/2026-10-20-lane.md';MATRIX='docs/plans/test-matrices/2026-10-20-lane.md'
def rebuild_packet(risk='R3',form='old',gate='ready,merge,manual',l3=None,test_plan=True,link=True,extra='',minimum='2',
                   scope='- scope item\n',ledger='| C1 | x | y | z | n |\n',recovery='- restore\n',plan=None):
    ws={'Risk':risk,'Plan Commit':plan or 'pending','Amendments':'none'}
    if form=='old':ws={'Phase':'implementing',**ws,'Coordinator':'c','Writer':'w','Final Review Minimum':minimum,'Human Gate':gate}
    elif gate is not None:ws['Human Gate']=gate
    text='# Plan Packet: lane\n\n## Workflow State\n\n'+''.join(f'- {k}: {v}\n' for k,v in ws.items())
    text+=f'\n## Risk\n\nRisk: {risk}\n\n## Scope\n\n{scope}\n## Acceptance Criteria\n\n- AC1\n\n## Contract Ledger\n\n{ledger}\n'
    if test_plan:text+='## Test Plan\n\n'+('Test Design Matrix: [m](test-matrices/2026-10-20-lane.md)\n' if link else '- none\n')+'\n'
    if l3 is not None:text+=f'## L3\n\n{l3}'
    if risk=='R4':text+=f'## Recovery\n\n{recovery}\n## Data Safety\n\n- data\n'
    return text+extra

class PacketForm(SyncCase):
    """PH7 / PH10: the form is the first add after the origin; the Phase line must agree."""
    def add(self,text,path=PKT):return self.repo.commit({path:text},'packet')
    def form(self,path=PKT):return g.packet_form(path,self.repo.base0,self.head())
    def test_form_from_first_add_parent(self):
        self.add(rebuild_packet());self.assertEqual(self.form(),'old')
        self.repo.commit({g.APPROVE:'#!/bin/sh\n'},'approve script');self.add(rebuild_packet()+'more\n')
        self.assertEqual(self.form(),'old')  # the first add after the origin decides
        other='docs/plans/2026-10-21-new.md';self.add(rebuild_packet(form='new'),other)
        self.assertEqual(self.form(other),'new')
        with self.assertRaisesRegex(g.GateError,'must not have a Phase line'):g.parse_packet(rebuild_packet(),'new')
        with self.assertRaisesRegex(g.GateError,'needs its Phase line'):g.parse_packet(rebuild_packet(form='new'),'old')
        with self.assertRaisesRegex(g.GateError,'R3 or R4'):g.parse_packet(rebuild_packet(form='new',risk='R2'),'new')
    def test_readded_path_and_rename_are_new(self):
        # A path that existed before the origin and is re-added later is judged by the re-add (range = origin..HEAD).
        self.repo.commit({g.APPROVE:'#!/bin/sh\n',PKT:rebuild_packet()},'old lane');old_origin=self.head()
        self.repo.commit({PKT:None},'archive');self.add(rebuild_packet())
        self.assertEqual(g.packet_form(PKT,old_origin,self.head()),'new')
        # PH10: a rename is not followed; the renamed path is a new add after plan-approve.sh.
        self.repo.move(PKT,'docs/plans/2026-10-22-renamed.md');self.repo.git('commit','-qm','rename')
        self.assertEqual(g.packet_form('docs/plans/2026-10-22-renamed.md',old_origin,self.head()),'new')
        with self.assertRaisesRegex(g.GateError,'never renamed or re-cut'):g.parse_packet(rebuild_packet(),'new')
    def test_unreadable_parent_tree_is_an_error(self):
        # Final review C3: a failed ls-tree of the add's parent is undecidable, never 'old'.
        self.add(rebuild_packet())
        real=self.repo.bridge
        def failing(*args,**kw):
            if args and args[0]=='ls-tree':raise g.GateError('command failed: git (exit 128)',2)
            return real(*args,**kw)
        with patch.object(g,'git',side_effect=failing),self.assertRaisesRegex(g.GateError,'tree を読めず'):self.form()
        self.assertEqual(self.form(),'old')  # a successful empty listing is the absence of plan-approve.sh
    def test_root_add_and_missing_add_are_errors(self):
        with self.assertRaisesRegex(g.GateError,'commit が見つからない'):self.form()
        self.repo.git('checkout','-q','--orphan','root');self.repo.git('rm','-rqf','.')
        root=self.repo.commit({PKT:rebuild_packet()},'root add')
        with self.assertRaisesRegex(g.GateError,'親が無'):g.packet_form(PKT,self.repo.base0,root)

class PacketReuse(SyncCase):
    """C1..C5, RC1..RC4, RC1b, GA1..GA4: lane docs commits against a packet in a synthetic repo."""
    exercise=RecordLifecycle.exercise;old=SyncRecords.old;rec=SyncRecords.rec;stop=SyncRecords.stop
    carried=SyncRecords.carried
    def setUp(self):
        super().setUp()
        self.repo.git('reset','-q','--hard',self.repo.base0)
        self.repo.source=self.repo.commit({PKT:rebuild_packet(l3='- PASS 基準: 9 pt 以上\n'),MATRIX:'## Manual\n\n- 9 pt 以上\n'},'lane + L3')
    def lane(self,files):return self.repo.commit(files,'lane docs')
    def edit(self,**kw):return self.lane({PKT:rebuild_packet(**kw)})
    def reset(self):self.repo.git('reset','-q','--hard',self.repo.source)
    def docs(self,old,req=NO_MANUAL,**kw):
        return self.rec(old,kind='review',req=req,stage='docs',**SYNC|dict(values=['https://example.invalid/p3'])|kw,packet=PKT)
    def docs_stop(self,old,*texts,req=NO_MANUAL,code=1,**kw):
        with self.assertRaises(g.GateError) as caught:self.docs(old,req=req,**kw)
        self.assertEqual((caught.exception.code,self.writes),(code,[]),str(caught.exception))
        for text in texts:self.assertIn(text,str(caught.exception))
    def carry(self,req=REQ):return self.rec(self.old(),kind='r4',req=req,packet=PKT)
    def status_ok(self,record,req=NO_MANUAL):
        with patch.object(g,'api',side_effect=AssertionError('status must not call GitHub here')):
            self.gate.nonci(dict(head=self.head(),base=self.repo.base,requirements=req,server=dict(record=record)))
    def test_c1_docs_commit_keeps_l3(self):
        self.lane({'docs/lane.md':'typo fixed\n'})
        self.assertEqual(self.carry()['manual'],self.carried|dict(source_head=self.repo.source))
        # Explicit A takes the same route.
        record=self.rec(self.old(),kind='manual',source=self.repo.source,approval=None,packet=PKT)
        self.assertEqual(record['manual']['source_head'],self.repo.source)
    def test_c2_l3_section_change_stops(self):
        self.edit(l3='- PASS 基準: 10 pt 以上\n')
        self.stop(self.old(),'L3 節が変わった',kind='r4',packet=PKT)
    def test_c3_runtime_unknown_workflow_and_rename_stop(self):
        # D-154: the same inputs still stop the carry with redo L3 as the only step; the reason is now the set.
        for files,path in (({'src/app.ts':'app2\n'},'src/app.ts'),({'weird/x.bin':'?\n'},'weird/x.bin'),
                           ({'docs/DEV_WORKFLOW.md':'gate\n'},'docs/DEV_WORKFLOW.md')):
            with self.subTest(path=path):
                self.reset();self.lane(files)
                message=self.stop(self.old(),'lane commit','集合の外',path,'next: redo L3','--outcome pending',kind='r4',packet=PKT)
                self.assertNotIn('--reuse-approval',message)
        self.reset();self.repo.move('src/x.ts','docs/x.md');self.repo.git('commit','-qm','rename into docs')
        message=self.stop(self.old(),'集合の外','src/x.ts','next: redo L3',kind='r4',packet=PKT)
        for absent in ('--reuse-approval','docs/x.md'):self.assertNotIn(absent,message)
    def test_c4_r4_never_takes_docs_route(self):
        # D-154 (TD-710 / TD-724): the machine still never carries an R4 lane's docs commit (no C, nothing written);
        # the next step is now B with two closures or redo L3, no longer redo L3 only.
        self.lane({'docs/lane.md':'typo\n'})
        self.stop(self.old(),'manual pass not carried','lane の commit の path: docs/lane.md','--reuse-approval POINTER',
                  '--outcome pending',RULE_LINE.format(2),kind='r4',req=REQ|dict(risk='R4'),packet=PKT)
    def test_c5_old_packet_without_l3_compares_test_plan_and_matrix(self):
        self.repo.git('reset','-q','--hard',self.repo.base0)
        self.repo.source=self.repo.commit({PKT:rebuild_packet(),MATRIX:'## Manual\n\n- 9 pt 以上\n'},'criteria in Test Plan + Matrix')
        two=rebuild_packet().replace('Test Design Matrix: [m](test-matrices/2026-10-20-lane.md)\n',
                                     '[a](test-matrices/2026-10-20-lane.md) [b](test-matrices/other.md)\n')
        cases=[({PKT:rebuild_packet().replace('Test Design Matrix: [m]','合格基準 10 pt。Test Design Matrix: [m]')},'L3 節が変わった'),
               ({MATRIX:'## Manual\n\n- 10 pt 以上\n'},'L3 節が変わった'),
               ({'docs/lane.md':'unrelated\n'},None),
               ({PKT:rebuild_packet(test_plan=False)},'比較対象が取れない'),
               ({PKT:rebuild_packet(link=False)},'比較対象が取れない'),
               ({PKT:two},'比較対象が取れない'),
               ({MATRIX:None},'比較対象が取れない')]
        for files,reason in cases:
            with self.subTest(reason=reason,files=sorted(files)):
                self.reset();self.lane(files)
                if reason:self.stop(self.old(),reason,kind='r4',packet=PKT)
                else:self.assertEqual(self.carry()['manual']['source_head'],self.repo.source)
    def test_rc1_docs_closure(self):
        self.lane({'docs/lane.md':'p3 typo\n'})
        record=self.docs(self.old(req=NO_MANUAL))
        self.assertEqual(record['review']['closure'],dict(head=self.head(),base=self.repo.base,sync_from=self.repo.source))
        record['manual']=dict(outcome='not-required',evidence=[])
        self.status_ok(record)
        # The status recheck still names a later code commit.
        self.repo.commit({'src/app.ts':'later\n'});record.update(head=self.head());record['review']['closure']['head']=self.head()
        with self.assertRaisesRegex(g.GateError,'not docs only'):self.status_ok(record)
    def test_rc1b_manual_free_r3_and_manual_change(self):
        self.repo.git('reset','-q','--hard',self.repo.base0)
        self.repo.source=self.repo.commit({PKT:rebuild_packet(form='new',gate=None)},'new form, no L3')
        self.lane({'docs/lane.md':'p3\n'})
        self.assertEqual(self.docs(self.old(req=NO_MANUAL))['review']['closure']['sync_from'],self.repo.source)
        self.reset();self.edit(form='new',gate=None,l3='- added\n')
        self.docs_stop(self.old(req=NO_MANUAL),'manual の要否')
    def test_rc2_gate_docs_plan_change_and_evidence(self):
        l3='- PASS 基準: 9 pt 以上\n'
        for files,text in (({'docs/DEV_WORKFLOW.md':'gate\n'},'workflow'),
                           ({PKT:rebuild_packet(l3=l3,scope='- more\n')},'計画の節が変わった: Scope'),
                           ({PKT:rebuild_packet(l3=l3).replace('- AC1','- AC1 widened')},'Acceptance Criteria'),
                           ({PKT:rebuild_packet(l3=l3,ledger='| C2 | x | y | z | n |\n')},'Contract Ledger')):
            with self.subTest(text=text):
                self.reset();self.lane(files)
                self.docs_stop(self.old(req=NO_MANUAL),text)
        self.reset();self.lane({'docs/lane.md':'p3\n'})
        self.docs_stop(self.old(req=NO_MANUAL),'--evidence',code=2,values=[])
    def test_rc3_old_l3_basis_change_stops_docs_closure(self):
        self.repo.git('reset','-q','--hard',self.repo.base0)
        self.repo.source=self.repo.commit({PKT:rebuild_packet(),MATRIX:'## Manual\n\n- 9 pt\n'},'old manual packet')
        for files in ({MATRIX:'## Manual\n\n- 10 pt\n'},{PKT:rebuild_packet().replace('Test Design Matrix','基準 10 pt。Test Design Matrix')}):
            with self.subTest(files=sorted(files)):
                self.reset();self.lane(files)
                self.docs_stop(self.old(req=NO_MANUAL),'L3 節が変わった')
    def test_rc_machine_closure_after_amendment_needs_audit(self):
        # GA (D-145 (7)) asks for an audited closure: neither the docs nor the sync machine closure may stand in for it.
        # Final review C4: with the same plan sections the next step is the audited closure, not a fresh broad.
        self.lane({'docs/lane.md':'p3\n'})
        amended=NO_MANUAL|dict(amendments=[self.repo.source])
        closure='a fresh broad is not needed; record --review-stage closure'
        self.docs_stop(self.old(req=NO_MANUAL),closure,req=amended)
        for stage in ('sync','docs'):
            with self.subTest(stage=stage),self.assertRaises(g.GateError) as caught:
                self.rec(self.old(req=NO_MANUAL),kind='review',req=amended,stage=stage,packet=PKT,
                         **SYNC|dict(values=['https://example.invalid/p3'] if stage=='docs' else []))
            self.assertIn(closure,str(caught.exception));self.assertNotIn('fresh broad required',str(caught.exception))
            self.assertEqual(self.writes,[])
        # Changed plan sections after the amendment still need a fresh broad.
        self.reset();self.edit(l3='- PASS 基準: 9 pt 以上\n',scope='- widened\n')
        self.docs_stop(self.old(req=NO_MANUAL),FRESH_BROAD,req=amended)
    def test_rc4_r4_rejected(self):
        self.lane({'docs/lane.md':'p3\n'})
        self.docs_stop(self.old(req=NO_MANUAL),'needs an R3',req=NO_MANUAL|dict(risk='R4'))
    # GA1..GA4: a Gated Amendment after the broad keeps it when the plan sections are byte-equal.
    def ga(self,risk='R3',**kw):
        self.repo.git('reset','-q','--hard',self.repo.base0)
        gate='ready,merge,r4' if risk=='R4' else 'ready,merge'
        broad=self.repo.commit({PKT:rebuild_packet(risk=risk,gate=gate)},'broad head')
        self.repo.commit({PKT:rebuild_packet(risk=risk,gate=gate,**kw)},'amendment');amended=self.head()
        record=good_record();record.update(head=self.head(),base=self.repo.base)
        record['review']['broad'].update(head=broad,base=self.repo.base,plan_commit=P,amendments=[])
        record['review']['closure']=dict(head=self.head(),base=self.repo.base,audit=dict(model='opus',run_ref='closure',evidence=['https://example.invalid/c']))
        record['manual']=dict(outcome='not-required',evidence=[]);record['r4']=dict(outcome='not-required',evidence=[])
        self.gate.args=args(packet=PKT)
        req=dict(risk=risk,plan_commit=P,amendments=[amended],minimum=2,manual=False,r4=False)
        return lambda:self.status_ok(record,req)
    def test_ga1_same_plan_sections_take_closure(self):
        self.ga(extra='\n## Review Response\n\n- amended wording\n')()
        # Without a packet (no sections to compare) the amendment still needs a fresh broad.
        check=self.ga(extra='\n## Review Response\n\n- x\n');self.gate.args=args()
        with self.assertRaisesRegex(g.GateError,'^'+re.escape(FRESH_BROAD)+'$'):check()
    def test_ga2_scope_change_or_unreadable_needs_fresh_broad(self):
        for kw in (dict(scope='- widened\n'),dict(extra='\n## Scope\n\n- duplicated\n')):
            with self.subTest(kw=kw),self.assertRaisesRegex(g.GateError,'^'+re.escape(FRESH_BROAD)+'$'):self.ga(**kw)()
    def test_ga3_ledger_change_needs_fresh_broad(self):
        with self.assertRaisesRegex(g.GateError,'^'+re.escape(FRESH_BROAD)+'$'):self.ga(ledger='| C9 | new | y | z | n |\n')()
    def test_ga4_r4_recovery_change_needs_fresh_broad(self):
        self.ga(risk='R4',extra='\n## Review Response\n\n- note\n')()
        with self.assertRaisesRegex(g.GateError,'^'+re.escape(FRESH_BROAD)+'$'):self.ga(risk='R4',recovery='- new restore\n')()

# D-154 (packet docs/plans/2026-11-14-sync-docs-conflict.md, Test Plan T1..T16): lane hands on the manual reuse route.
FD='docs/function-design/24-lane.md';TEST_TS='src/test/a.test.ts';SD_TEST='src/features/x/Y.sd.test.tsx'
R4=REQ|dict(risk='R4');R2=dict(risk='R2',plan_commit=None,amendments=[],minimum=1,manual=True,r4=False)
# AC6: paths outside the set, refused inside a merge and as a lane commit alike.
OUTSIDE_SET=('src/lib/x.ts','docs/DEV_WORKFLOW.md','src-tauri/tests/x.rs','src/routes/foo.test.tsx','src/test/.env.test')

class Hands(SyncCase):
    """T1..T16 / MG-D13, D-154: hand-resolved sync merges and lane commits inside the set (docs, frontend test files)."""
    exercise=RecordLifecycle.exercise;old=SyncRecords.old;rec=SyncRecords.rec;stop=SyncRecords.stop;status=SyncRecords.status
    carried=SyncRecords.carried
    def setUp(self):
        super().setUp();self.first=self.repo.source
    def restart(self):
        """Back to the seed: main at the base, the lane at its first L3 version."""
        self.repo.git('reset','-q','--hard',self.first);self.repo.git('branch','-f','main',self.repo.base0)
        self.repo.base=self.repo.base0;self.repo.source=self.first
    def packet_lane(self,**kw):
        """A lane whose L3 version adds the packet (old form with a `## L3` section unless told otherwise)."""
        self.restart();self.repo.git('reset','-q','--hard',self.repo.base0)
        self.repo.source=self.repo.commit({PKT:rebuild_packet(**dict(l3='- PASS 基準: 9 pt 以上\n')|kw),MATRIX:'## Manual\n\n- 9 pt 以上\n'},'lane + L3')
    def lane_side(self,files):
        """The lane's own change before L3; its commit is the L3 version."""
        self.repo.source=self.repo.commit(files,'lane before L3');return self.repo.source
    def resolve(self,files,main=None):
        """main changes the same paths (and `main`); the lane syncs and resolves each conflict by hand to `files`."""
        self.repo.main({path:'main side\n' for path in files}|(main or {}));return self.repo.sync(files=files)
    def hand_sync(self,main=None):
        self.lane_side({'docs/a.md':'lane side\n'});return self.resolve({'docs/a.md':'both\n'},main)
    def docs_sync(self):
        self.repo.main({'docs/b.md':'b\n'});return self.repo.sync()
    def walk(self):return self.gate.sync_merges(self.repo.source,self.head(),self.repo.base,hands=True)
    def b(self,old=None,approval=APPROVAL,**kw):
        """record --kind manual --reuse-from SOURCE [--reuse-approval POINTER]: B, or the explicit A with approval=None."""
        old=old or self.old()
        return self.rec(old,kind='manual',source=old['manual'].get('source_head',old['head']),approval=approval,**kw)
    def b_stop(self,old=None,*texts,approval=None,**kw):
        old=old or self.old()
        return self.stop(old,*texts,kind='manual',source=old['manual'].get('source_head',old['head']),approval=approval,**kw)
    def shapes(self):
        """AC6: the lane hands B takes, as (name, build, requirements, extra record arguments)."""
        def conflict(paths,main=None,**packet):
            def build():
                self.packet_lane(**packet);self.lane_side({path:'lane side\n' for path in paths})
                self.resolve({path:'both\n' for path in paths},main)
            return build
        def commit(files,packet=True,**kw):
            def build():
                self.packet_lane(**kw) if packet else self.restart()
                self.repo.commit(files)
            return build
        r4=dict(risk='R4',gate='ready,merge,manual,r4');packet=dict(packet=PKT)
        return [('#236: docs and function-design conflicts, main brings code',conflict(['docs/a.md',FD],{'src/app.ts':'app2\n'}),REQ,packet),
                ('#216: src/test conflict',conflict([TEST_TS]),REQ,packet),
                ('#228: sd.test.tsx and function-design conflicts on R4',conflict([SD_TEST,FD],**r4),R4,packet),
                ('R3 function-design lane commit',commit({FD:'design\n'}),REQ,packet),
                ('R4 docs lane commit',commit({'docs/lane.md':'typo\n'},**r4),R4,packet),
                ('no-packet R0/R1 docs lane commit',commit({'docs/lane.md':'more\n'},packet=False),LOW,{})]

    def test_hands_resolved_paths_in_set_only(self):
        # T1: conflicts in docs and function-design resolved by hand, plus an edit of a path that did not conflict.
        self.lane_side({'docs/a.md':'lane side\n',FD:'lane side\n'})
        self.repo.main({'docs/a.md':'main side\n',FD:'main side\n','docs/b.md':'b\n'})
        head=self.repo.sync(files={'docs/a.md':'both\n',FD:'both\n','docs/lane.md':'edited inside the merge\n'})
        self.assertEqual([m[0] for m in self.walk()],[head])
        self.assertEqual((self.gate.resolved,self.gate.lane),({'docs/a.md',FD,'docs/lane.md'},set()))
        self.refuse('merge '+head,'differs from the automatic merge','docs/a.md')
        for path in ('src/lib/x.ts','weird/x.bin','docs/DEV_WORKFLOW.md'):
            with self.subTest(path=path):
                self.restart();self.repo.main({'docs/b.md':'b\n'})
                head=self.repo.sync(files={path:'edited inside the merge\n','docs/lane.md':'inside the set\n'})
                with self.assertRaises(g.GateError) as caught:self.walk()
                message=str(caught.exception)
                self.assertEqual(caught.exception.code,1,message)
                for text in ('merge '+head,'集合の外',path):self.assertIn(text,message)
                self.assertNotIn('docs/lane.md',message)
    def test_hands_set_frontend_test_files_exact(self):
        # T2 (TD-706 / TD-709): the set is exact. `**` is zero or more directories; under src/routes only `-` files.
        inside=['src/test/setup.ts','src/test/deep/dir/helper.tsx',TEST_TS,'src/a.test.ts','src/a.test.tsx',SD_TEST,
                'src/features/x/deep/z.test.ts','src/routes/-x.test.tsx','src/routes/settings/-logs.test.ts','docs/x.md',FD]
        near=['src/testing/x.ts','src/lib/test.ts','src/a.test.ts.bak','src/a.test.js','src/routes/foo.test.tsx',
              'src/routes/settings/logs.test.ts','src/test/.env.test','src-tauri/tests/x.rs','src-tauri/src/a/b.rs',
              'src/lib/x.ts','docs/DEV_WORKFLOW.md',GEN_BIND,'weird/x.bin']
        self.assertEqual(g.outside(CLASSIFIER,inside+near),near)
        self.docs_sync();self.repo.commit({path:'lane\n' for path in inside})
        self.walk();self.assertEqual(self.gate.lane,set(inside))
        # AC6: outside the set stops with the set as the reason and redo L3 as the only step, with or without approval.
        for path in OUTSIDE_SET:
            for form in ('lane commit','merge'):
                with self.subTest(path=path,form=form):
                    self.restart();self.repo.main({'docs/b.md':'b\n'})
                    if form=='merge':self.repo.sync(files={path:'by hand\n'})
                    else:self.repo.sync();self.repo.commit({path:'lane\n'})
                    message=self.stop(self.old(),form,'集合の外',path,'next: redo L3','--outcome pending')
                    self.assertNotIn('--reuse-approval',message)
                    self.b_stop(None,form,'集合の外',path,approval=APPROVAL)
    def test_hands_lane_commit_routes(self):
        # T3 (TD-724). C: a packet R3 lane's docs-only commit is carried by the machine, with no approval.
        self.packet_lane();self.repo.commit({'docs/lane.md':'typo\n'})
        self.assertEqual(self.rec(self.old(),kind='r4',packet=PKT)['manual'],self.carried|dict(source_head=self.repo.source))
        # Not C but inside the set: never carried, never redo-only; B is named and works.
        for files in ({FD:'design\n'},{TEST_TS:'test\n'},{'docs/lane.md':'typo\n',SD_TEST:'test\n'}):
            with self.subTest(files=sorted(files)):
                self.packet_lane();self.repo.commit(files)
                message=self.stop(self.old(),'manual pass not carried','--reuse-approval POINTER',kind='r4',packet=PKT)
                self.assertIn('lane の commit の path: '+', '.join(sorted(files)),message.split('\n'))
                self.assertEqual(self.b(packet=PKT)['manual'],self.carried|dict(source_head=self.repo.source,reuse_approval=APPROVAL))
        # A C commit next to one that is not C: B, and only the commit that is not C is named.
        self.packet_lane();self.repo.commit({'docs/lane.md':'typo\n'});self.repo.commit({FD:'design\n'})
        self.assertIn('lane の commit の path: '+FD,self.stop(self.old(),kind='r4',packet=PKT).split('\n'))
        # An R4 lane's docs commit is not C: B.
        self.packet_lane();self.repo.commit({'docs/lane.md':'typo\n'})
        message=self.stop(self.old(),'--reuse-approval POINTER',kind='r4',req=R4,packet=PKT)
        self.assertIn('lane の commit の path: docs/lane.md',message.split('\n'))
        # Outside the set: refused, redo L3 only.
        self.packet_lane();lane=self.repo.commit({'src/lib/x.ts':'x\n'})
        message=self.stop(self.old(),'lane commit '+lane,'集合の外','src/lib/x.ts','next: redo L3',kind='r4',packet=PKT)
        self.assertNotIn('--reuse-approval',message)
        # A column without a merge is taken for lane commits only (C, or the set). Where C does not apply (an R4 lane,
        # a lane without a packet), a regeneration of generated files alone is not carried: as before D-154, redo L3.
        for name,build,req,kw in (('R4',lambda:self.packet_lane(risk='R4',gate='ready,merge,manual,r4'),R4,dict(packet=PKT)),
                                  ('no packet',self.restart,LOW,{})):
            with self.subTest(regeneration_without_merge=name):
                build();self.repo.commit({GEN_TRACE:'t1\nt2\nt3\nregenerated\n'},'regenerate')
                message=self.stop(self.old(req=req),'manual pass not reusable: no sync merge','next: redo L3',kind='r4',req=req,**kw)
                self.assertNotIn('--reuse-approval',message)
                self.b_stop(self.old(req=req),'no sync merge',approval=APPROVAL,req=req,**kw)
    def test_sync_merge_default_stays_strict(self):
        # T4: like scripts/plan-approve.sh, a gate that ran neither __init__ nor sync_merges calls sync_merge directly.
        # The classifier is read from the synthetic base's own file, so a refusal here is a verdict, not a failed read.
        path='scripts/ci/classify-changes.sh'
        self.lane_side({'docs/a.md':'lane side\n'})
        self.repo.main({'docs/a.md':'main side\n',path:CLASSIFIER})
        head=self.repo.sync(files={'docs/a.md':'both\n'})
        first,second=self.repo.git('rev-list','--parents','-n','1',head).split()[1:]
        gate=object.__new__(g.Gate)
        with patch.object(gate,'contents',side_effect=lambda name,ref:self.repo.git('show',f'{ref}:{name}')) as contents:
            with self.assertRaises(g.GateError) as caught:gate.sync_merge(head,first,second,self.repo.base)
            self.assertIn('differs from the automatic merge (conflict or edit) at docs/a.md',str(caught.exception))
            contents.assert_not_called()
            self.assertEqual((gate.resolved,gate.lane,gate.closures),((),(),2))
            self.assertEqual(gate.sync_merge(head,first,second,self.repo.base,hands=True),
                             (head,first,second,self.repo.git('merge-base',first,second)))
            contents.assert_called_once_with(path,self.repo.base)
        self.assertEqual(gate.resolved,{'docs/a.md'})
        self.assertEqual((g.Gate.resolved,g.Gate.lane,g.Gate.closures),((),(),2))
        # The default of the walk and of reusable refuse the same merge and leave the new attributes alone.
        for check in (self.gate.sync_merges,self.gate.reusable):
            with self.subTest(check=check.__name__),self.assertRaisesRegex(g.GateError,'differs from the automatic merge'):
                check(self.repo.source,head,self.repo.base)
        self.assertEqual((self.gate.resolved,self.gate.lane),((),()))
    def test_hands_never_auto_carry(self):
        # T5: a column with a lane hand is never carried by the machine, whether or not the old manual has an approval.
        builds=(('手で解いた path: docs/a.md',self.hand_sync),
                ('lane の commit の path: '+FD,lambda:(self.docs_sync(),self.repo.commit({FD:'design\n'}))))
        for line,build in builds:
            for approved in (False,True):
                self.restart();build()
                old=self.old(**(dict(source_head=self.first,reuse_approval=APPROVAL) if approved else {}))
                source=old['manual'].get('source_head',old['head'])
                for kind in ('r4','review'):
                    with self.subTest(line=line,approved=approved,kind=kind):
                        message=self.stop(old,'manual pass not carried','--reuse-from '+source+' --reuse-approval POINTER',
                                          '--outcome pending',kind=kind)
                        self.assertIn(line,message.split('\n'))
    def test_hands_reuse_needs_cli_approval(self):
        # T6 / AC6: every shape is reused by B, and a record without --reuse-approval writes nothing.
        for name,build,req,kw in self.shapes():
            with self.subTest(shape=name):
                build();old=self.old(req=req)
                self.b_stop(old,'needs --reuse-approval',RULE_LINE.format(2 if req['risk']=='R4' else 1),req=req,**kw)
                record=self.b(old,req=req,**kw)
                self.assertEqual(record['manual'],self.carried|dict(source_head=self.repo.source,reuse_approval=APPROVAL))
                self.assertEqual(record['r4']['outcome'],'pending' if req['r4'] else 'not-required')
        # An approval already on the old manual never stands in for this record's own --reuse-approval.
        self.restart();self.hand_sync()
        approved=self.old(source_head=self.first,reuse_approval='https://example.invalid/older')
        self.b_stop(approved,'needs --reuse-approval','手で解いた path: docs/a.md')
        self.assertEqual(self.b(approved)['manual'],self.carried|dict(source_head=self.first,reuse_approval=APPROVAL))
    def test_hands_reject_machine_closure(self):
        # T7 / AC6: --review-stage sync and docs never write a machine closure over a lane hand.
        for name,build,req,kw in self.shapes():
            with self.subTest(shape=name):
                build()
                self.stop(self.old(req=req),kind='review',req=req,stage='sync',**SYNC|kw)
                if req['minimum']:
                    free=req|dict(manual=False)
                    self.stop(self.old(req=free),'sync closure not allowed','監査の closure を要る',kind='review',req=free,stage='sync',**SYNC|kw)
        docs=dict(kind='review',req=NO_MANUAL,stage='docs',packet=PKT,**SYNC|dict(values=['https://example.invalid/p3']))
        self.packet_lane();self.repo.commit({FD:'design\n'})
        self.stop(self.old(req=NO_MANUAL),'docs closure not allowed','not docs only','監査の closure を要る',**docs)
        self.packet_lane();head=self.hand_sync()
        self.stop(self.old(req=NO_MANUAL),'docs closure not allowed','merge '+head+' differs from the automatic merge','docs/a.md',**docs)
    def test_nonci_rechecks_hands(self):
        # T8: status rechecks the reuse from the L3 version; a lane hand needs the manual's reuse_approval.
        head=self.hand_sync()
        record=self.old(head=head,base=self.repo.base,req=LOW,source_head=self.repo.source)
        approved=record|dict(manual=record['manual']|dict(reuse_approval=APPROVAL))
        with self.assertRaisesRegex(g.GateError,'lane changes without approval: docs/a.md$'):self.status(record,LOW)
        self.status(approved,LOW)
        # The machine closure's recheck keeps the default: a sync_from range holding the same hand is refused.
        closure=self.old(head=head,base=self.repo.base,req=NO_MANUAL);closure['manual']=dict(outcome='not-required',evidence=[])
        closure['review']['broad'].update(head=self.repo.source,base=self.repo.base0)
        closure['review']['closure']=dict(head=head,base=self.repo.base,sync_from=self.repo.source)
        with self.assertRaisesRegex(g.GateError,'merge '+head+' differs from the automatic merge'):self.status(closure,NO_MANUAL)
        record['head']=approved['head']=self.repo.commit({TEST_TS:'test\n'})
        with self.assertRaisesRegex(g.GateError,'lane changes without approval: docs/a.md, '+TEST_TS+'$'):self.status(record,LOW)
        self.status(approved,LOW)
    def test_hands_r4_reuses_manual_keeps_fresh_r4(self):
        # T9 (TD-710), the #228 shape: an R4 lane reuses the manual by B; the r4 approval is never reused.
        self.packet_lane(risk='R4',gate='ready,merge,manual,r4')
        self.lane_side({SD_TEST:'lane side\n',FD:'lane side\n'});self.resolve({SD_TEST:'both\n',FD:'both\n'})
        old=self.old(req=R4)
        self.assertEqual(old['r4']['outcome'],'pass')
        message=self.stop(old,'manual pass not carried','--reuse-approval POINTER',kind='review',req=R4,packet=PKT)
        # main changed the test file too (that is the conflict), so it is also main-side code by the code-free condition.
        self.assertEqual(message.split('\n')[1:],['手で解いた path: '+FD+', '+SD_TEST,'取り込む main 側の code: '+SD_TEST,RULE_LINE.format(2)])
        record=self.b(old,req=R4,packet=PKT)
        self.assertEqual(record['manual'],self.carried|dict(source_head=self.repo.source,reuse_approval=APPROVAL))
        self.assertEqual(record['r4'],dict(outcome='pending',evidence=[]))
        # With the review closed at this head, status still waits for a fresh r4.
        record['review']['outcome']='pass'
        record['review']['closure']=dict(head=self.head(),base=self.repo.base,audit=dict(model='codex',run_ref='b',evidence=['https://example.invalid/b']))
        with self.assertRaisesRegex(g.GateError,'^r4 incomplete$'):self.status(record,R4)
    def test_hands_l3_basis_change_stops_before_write(self):
        # T10 / AC7 (a): an old-form packet without `## L3` links the Matrix; the lane resolves another doc by hand
        # and the Matrix change arrives from main by the automatic merge. No docs commit (C) is in the column.
        def build(matrix):
            self.restart();self.repo.main({MATRIX:'## Manual\n\n- 9 pt 以上\n'});start=self.repo.base
            self.repo.git('reset','-q','--hard',start)
            self.repo.source=self.repo.commit({PKT:rebuild_packet(),'docs/a.md':'lane side\n'},'lane + packet')
            self.resolve({'docs/a.md':'both\n'},main={MATRIX:matrix})
            return self.old(base=start)
        old=build('## Manual\n\n- 10 pt 以上\n')
        self.walk();self.assertEqual((self.gate.resolved,self.gate.docs_commits),({'docs/a.md'},[]))
        self.b_stop(old,'manual pass not reusable: L3 節が変わった',approval=APPROVAL,packet=PKT)
        self.assertNotIn('--reuse-approval',self.stop(old,'L3 節が変わった','next: redo L3',kind='r4',packet=PKT))
        # Control: the same shape with the Matrix unchanged is reused.
        self.assertEqual(self.b(build('## Manual\n\n- 9 pt 以上\n'),packet=PKT)['manual']['reuse_approval'],APPROVAL)
        # (b): a function-design lane commit that also changes the `## L3` section.
        self.packet_lane();self.repo.commit({FD:'design\n',PKT:rebuild_packet(l3='- PASS 基準: 10 pt 以上\n')})
        self.walk();self.assertEqual((self.gate.lane,self.gate.docs_commits),({FD,PKT},[]))
        self.b_stop(None,'manual pass not reusable: L3 節が変わった',approval=APPROVAL,packet=PKT)
    def test_hands_without_packet_reuses_with_approval(self):
        # T11 (TD-711): a lane without a packet has no L3 basis in the repo to compare; B works and never reads a packet.
        builds=(('resolved',self.hand_sync),('lane commit',lambda:self.repo.commit({'docs/lane.md':'more\n'})))
        for req in (R2,LOW):
            for name,build in builds:
                with self.subTest(risk=req['risk'],hand=name):
                    self.restart();build();old=self.old(req=req)
                    with patch.object(self.gate,'packet_at',side_effect=AssertionError('a lane without a packet has none to read')):
                        self.b_stop(old,'needs --reuse-approval',req=req)
                        record=self.b(old,req=req)
                    self.assertEqual(record['manual'],self.carried|dict(source_head=self.repo.source,reuse_approval=APPROVAL))
    def test_hands_guidance_names_kinds_and_points_to_rule(self):
        # T12: one line per kind that has any path, every path sorted, then the one line naming the count and the rule.
        self.lane_side({'docs/c.md':'lane side\n','docs/a.md':'lane side\n'})
        self.resolve({'docs/c.md':'both\n','docs/a.md':'both\n'},main={'src/x.ts':'x2\n','src/app.ts':'app2\n'})
        self.repo.commit({TEST_TS:'test\n',FD:'design\n'})
        message=self.stop(self.old(),'manual pass not carried','--reuse-from '+self.repo.source+' --reuse-approval POINTER',
                          '(redo L3)','--outcome pending')
        self.assertEqual(message.split('\n')[1:],['手で解いた path: docs/a.md, docs/c.md','lane の commit の path: '+FD+', '+TEST_TS,
                                                  '取り込む main 側の code: src/app.ts, src/x.ts',RULE_LINE.format(1)])
        self.assertEqual(self.b_stop(None,'needs --reuse-approval').split('\n')[1:],message.split('\n')[1:])
        # AC6, the #236 shape: the hand-resolved paths and the code are on separate lines; no line for a kind with none.
        self.shapes()[0][1]()
        message=self.stop(self.old(),kind='r4',packet=PKT)
        self.assertEqual(message.split('\n')[1:],['手で解いた path: docs/a.md, '+FD,'取り込む main 側の code: src/app.ts',RULE_LINE.format(1)])
        self.restart();self.hand_sync()
        self.assertEqual(self.stop(self.old()).split('\n')[1:],['手で解いた path: docs/a.md',RULE_LINE.format(1)])
        # No lane hand and two closures (main brings app code; D-185: the lane diff touches a migration): both sentences
        # are the ones before D-154, byte for byte.
        self.restart();self.repo.main({'src/app.ts':'app2\n'});self.repo.sync();self.gate.migration=True
        message=self.stop(self.old())
        b=self.gate.cli('--kind','manual','--outcome','pass','--evidence',LANE_EVIDENCE[0],'--reuse-from',self.repo.source,'--reuse-approval','POINTER')
        pending=self.gate.cli('--kind','manual','--outcome','pending','--evidence','POINTER')
        self.assertEqual(message,'manual pass not carried: the sync brings code src/app.ts. Nothing written; next is one of:'
                         f" (B, needs two sync closures and the owner's one-line approval) {b} | (redo L3) {pending}")
        self.assertEqual(self.b_stop(),'the sync brings code src/app.ts; --reuse-from alone needs a code-free sync'
                         " (B: add --reuse-approval POINTER after two sync closures and the owner's approval)")
        # The refusing side names the set and the path, and only redo L3.
        self.restart();self.repo.main({'docs/b.md':'b\n'});head=self.repo.sync(files={'src/lib/x.ts':'x\n'})
        message=self.stop(self.old(),'manual pass not reusable: merge '+head,'集合の外','src/lib/x.ts','next: redo L3')
        for absent in ('--reuse-approval','見るものと合否','\n'):self.assertNotIn(absent,message)
    def test_hands_l3_reason_precedes_approval(self):
        # T13: with a changed L3 basis, lane hands and main-side code together, only the L3 reason is given.
        self.packet_lane();self.lane_side({'docs/a.md':'lane side\n'})
        self.resolve({'docs/a.md':'both\n'},main={'src/app.ts':'app2\n'})
        self.repo.commit({FD:'design\n',PKT:rebuild_packet(l3='- PASS 基準: 10 pt 以上\n')})
        old=self.old()
        def only_l3(message):
            self.assertIn('L3 節が変わった',message)
            for other in ('--reuse-approval','without approval','brings code','src/app.ts','見るものと合否'):self.assertNotIn(other,message)
        with self.subTest(place='carry_manual'):only_l3(self.stop(old,kind='r4',packet=PKT))
        for approval in (APPROVAL,None):
            with self.subTest(place='record --reuse-from',approval=approval):only_l3(self.b_stop(old,approval=approval,packet=PKT))
        for extra in ({},dict(reuse_approval=APPROVAL)):
            with self.subTest(place='nonci',extra=sorted(extra)):
                record=self.old(head=self.head(),base=self.repo.base,source_head=self.repo.source,**extra)
                with self.assertRaises(g.GateError) as caught:self.status(record,REQ)
                only_l3(str(caught.exception))
    def test_hands_decision_log_union_mismatch_goes_to_review(self):
        # T14: on the reuse route a decision-log result that is not the union is a hand-resolved path like any other.
        self.lane_side({DLOG:SEED[DLOG]+'\nD-2 lane\n'});self.repo.main({DLOG:SEED[DLOG]+'\nD-3 main\n'})
        head=self.repo.sync(files={DLOG:SEED[DLOG]+'\nD-3 main\n\nD-2 lane\n'})
        self.refuse('merge '+head,'resolves '+DLOG+' differently from the union')
        self.assertEqual([m[0] for m in self.walk()],[head]);self.assertEqual(self.gate.resolved,{DLOG})
        self.assertIn('手で解いた path: '+DLOG,self.stop(self.old()).split('\n'))
        # The union result is not a hand-resolved path: the machine carries the manual (A).
        self.repo.git('reset','-q','--hard',self.repo.source);self.repo.sync(union=True)
        self.walk();self.assertEqual((self.gate.resolved,self.gate.lane),(set(),set()))
        self.assertEqual(self.rec(self.old())['manual'],self.carried|dict(source_head=self.repo.source))
    def test_hands_chain(self):
        # T15 / AC8: B, then a code-free sync is A (the old approval stays and status passes); a new lane hand after
        # that needs a new --reuse-approval. The range each record judges starts at the old record's head.
        free=dict(kind='r4',req=LOW,outcome='not-required',values=[])
        self.hand_sync();l3=self.repo.source
        b1=self.b(self.old(req=LOW),req=LOW)
        self.docs_sync()
        a=self.rec(b1,**free)
        self.assertEqual(a['manual'],self.carried|dict(source_head=l3,reuse_approval=APPROVAL))
        self.status(a,LOW)
        self.repo.commit({TEST_TS:'test\n'})
        message=self.stop(a,'manual pass not carried','--reuse-from '+l3+' --reuse-approval POINTER',**free)
        self.assertEqual(message.split('\n')[1:],['lane の commit の path: '+TEST_TS,RULE_LINE.format(1)])
        self.b_stop(a,'needs --reuse-approval',req=LOW)
        newer='https://example.invalid/owner-2'
        b2=self.b(a,approval=newer,req=LOW)
        self.assertEqual(b2['manual'],self.carried|dict(source_head=l3,reuse_approval=newer))
        self.status(b2,LOW)
        # A fix commit after a failed closure joins the same rule, named next to the earlier merge's paths.
        self.restart();self.hand_sync();self.repo.commit({'docs/a.md':'both, fixed\n'})
        message=self.stop(self.old(req=LOW),**free)
        self.assertEqual(message.split('\n')[1:],['手で解いた path: docs/a.md','lane の commit の path: docs/a.md',RULE_LINE.format(1)])
    def test_hands_chain_l3_basis_change_stops_before_write(self):
        # Final review round 1 (P2) / MG-D13 L3 の比較: after a first reuse, a sync that only brings a changed L3 basis
        # holds no new lane hand, yet the column since the L3 version does. Both record routes judge that same range
        # nonci rechecks: they stop on the L3 reason before any write. With the basis unchanged the manual is carried.
        nine,ten='## Manual\n\n- 9 pt 以上\n','## Manual\n\n- 10 pt 以上\n'
        newer='https://example.invalid/owner-2'
        def by_hand(req):
            self.resolve({'docs/a.md':'both\n'});return self.b(self.old(base=self.start,req=req),req=req,packet=PKT)
        def twice(req):
            first=by_hand(req);self.repo.commit({FD:'design\n'});return self.b(first,approval=newer,req=req,packet=PKT)
        def c_only(req):
            self.repo.commit({'docs/lane.md':'typo\n'});return self.rec(self.old(base=self.start,req=req),kind='r4',req=req,packet=PKT)
        r4=dict(risk='R4',gate='ready,merge,manual,r4')
        for name,first,req,packet in (('B by hand',by_hand,REQ,{}),('B twice',twice,REQ,{}),('C only',c_only,REQ,{}),('B by hand on R4',by_hand,R4,r4)):
            for matrix in (ten,nine):
                with self.subTest(first=name,basis_changed=matrix==ten):
                    # main holds the Matrix; the lane's L3 version adds an old-form packet (no `## L3`) that links it.
                    self.restart();self.repo.main({MATRIX:nine});self.start=self.repo.base
                    self.repo.git('reset','-q','--hard',self.start)
                    self.repo.source=self.repo.commit({PKT:rebuild_packet(**packet),'docs/a.md':'lane side\n'},'lane + packet')
                    reused=first(req)
                    self.assertEqual(reused['manual']['source_head'],self.repo.source)
                    self.repo.main({MATRIX:matrix,'docs/b.md':'b\n'});self.repo.sync()
                    current=self.old(head=self.head(),base=self.repo.base,req=req);current['manual']=reused['manual']
                    if matrix==nine:
                        self.assertEqual(self.rec(reused,kind='r4',req=req,packet=PKT)['manual'],reused['manual'])
                        self.assertEqual(len(self.writes),1)
                        self.status(current,req)
                        continue
                    message=self.stop(reused,'manual pass not reusable: L3 節が変わった','next: redo L3',kind='r4',req=req,packet=PKT)
                    self.assertNotIn('--reuse-approval',message)
                    for approval in (None,newer):
                        self.b_stop(reused,'manual pass not reusable: L3 節が変わった',approval=approval,req=req,packet=PKT)
                    with self.assertRaisesRegex(g.GateError,'L3 節が変わった'):self.status(current,req)
    def test_hands_guidance_closure_count_ignores_main_paths(self):
        # T16 / AC9 (TD-728 / TD-729), rewritten by D-185 (S6): the main-side paths of the guided range no longer
        # decide the count; R3 and below take one closure whatever main brings (R4 and a migration: the test below).
        def count(expected,old=None,req=REQ,**kw):
            message=self.stop(old or self.old(req=req),'manual pass not carried',RULE_LINE.format(expected),req=req,**kw)
            self.assertNotIn(RULE_LINE.format(3-expected),message)
        def hand(main=None):self.restart();self.hand_sync(main)
        for name,main,expected in (('a: docs only',None,1),('b: app code',{'src/lib/x.ts':'x\n'},1),
                                   ('c: frontend test file and the generated traceability doc',{TEST_TS:'test\n',GEN_TRACE:'t1\nt2\nt3\nt4\n'},1),
                                   ('d: gate document',{'docs/DEV_WORKFLOW.md':'gate\n'},1),('d: generated binding',{GEN_BIND:'b2\n'},1)):
            with self.subTest(case=name):hand(main);count(expected)
        with self.subTest(case='e: lane commit, no merge'):
            self.packet_lane();self.repo.commit({FD:'design\n'});count(1,packet=PKT)
        with self.subTest(case='f: lane commit after a recorded code B'):
            self.restart();self.repo.main({'src/app.ts':'app2\n'});self.repo.sync();b=self.b()
            self.repo.commit({FD:'design\n'});count(1,old=b)
        with self.subTest(case='g: R4'):hand();count(2,req=R4)
        with self.subTest(case='h: no-packet R0/R1'):hand();count(1,req=LOW)
        # (i): no lane hand, main brings a frontend test file only (today's B): both sentences say the same count.
        for req,words,other in ((REQ,'one sync closure','two sync closures'),(R4,'two sync closures','one sync closure')):
            with self.subTest(case='i',risk=req['risk']):
                self.restart();self.repo.main({TEST_TS:'test\n'});self.repo.sync();old=self.old(req=req)
                carry=self.stop(old,'manual pass not carried: the sync brings code '+TEST_TS,'needs '+words+' and',req=req)
                refuse=self.b_stop(old,'the sync brings code '+TEST_TS,'after '+words+' and',req=req)
                for message in (carry,refuse):
                    self.assertNotIn(other,message);self.assertNotIn('見るものと合否',message)

    def test_b_closure_count_r4_or_migration_two_else_one(self):
        # AC5 / D-185 (S6): two B closures for R4 or a lane whose PR diff (base to head) touches MIGRATION, else one,
        # whatever the main side brings (app code here).
        for req,migration,expected in ((REQ,False,1),(REQ,True,2),(R4,False,2),(R2,False,1),(R2,True,2),(LOW,False,1)):
            with self.subTest(risk=req['risk'],migration=migration):
                self.restart();self.hand_sync({'src/app.ts':'app2\n'});self.gate.migration=migration
                message=self.stop(self.old(req=req),'manual pass not carried',RULE_LINE.format(expected),req=req)
                self.assertNotIn(RULE_LINE.format(3-expected),message)
        with self.subTest(case='requirements never read the PR files: the two-closure side'):
            self.restart();self.hand_sync({'src/app.ts':'app2\n'});del self.gate.migration
            self.assertNotIn(RULE_LINE.format(1),self.stop(self.old(req=REQ),'manual pass not carried',RULE_LINE.format(2),req=REQ))
        # requirements reads it from the PR's files, both sides of a rename (the no-packet route then stops on it).
        gate=object.__new__(g.Gate);gate.endpoint='repos/'+g.REPO
        pr=dict(head=dict(sha=H),base=dict(sha=B),body='Risk: R2（目視: 不要）')
        tree=dict(truncated=False,tree=[dict(path='src/features/x/view.tsx',mode='100644',type='blob')])
        for files,migration in (([dict(filename='src/features/x/view.tsx',status='modified')],False),
                                ([dict(filename='src-tauri/src/db/old.rs',previous_filename='src-tauri/src/db/migration.rs',status='renamed')],True)):
            with self.subTest(migration=migration),patch.object(g,'api',side_effect=lambda path,**kw:tree if '/git/trees/' in path else [files]), \
                    patch.object(gate,'contents',side_effect=lambda name,ref:HELPER_TEXT if name==HELPER else CLASSIFIER):
                gate.args=args(risk='R2');gate.migration=None
                try:gate.requirements(pr)
                except g.GateError as error:self.assertTrue(migration,error)
                self.assertIs(gate.migration,migration)

class NewForm(unittest.TestCase):
    """MN1..MN5, PH1..PH3 at the parser."""
    def parse(self,form='new',**kw):return g.parse_packet(rebuild_packet(form=form,**kw),form)
    def test_mn1_mn3_derived(self):
        self.assertEqual(self.parse(gate=None,plan=P),dict(risk='R3',plan_commit=P,amendments=[],minimum=2,manual=False,r4=False))
        self.assertEqual(self.parse(gate=None,risk='R4',plan=P),dict(risk='R4',plan_commit=P,amendments=[],minimum=2,manual=False,r4=True))
        self.assertTrue(self.parse(gate=None,l3='- PASS\n')['manual'])
        # A heading inside a code fence is not the L3 section.
        self.assertFalse(self.parse(gate=None,extra='\n```\n## L3\n```\n')['manual'])
    def test_mn2_written_minimum_only_raises_and_old_keeps_written(self):
        text=rebuild_packet(form='new',gate=None).replace('- Amendments: none\n','- Amendments: none\n- Final Review Minimum: 1\n')
        self.assertEqual(g.parse_packet(text,'new')['minimum'],2)
        self.assertEqual(self.parse(form='old',minimum='1')['minimum'],1)
    def test_mn3_mn5_written_gates_are_kept(self):
        self.assertTrue(self.parse(gate='ready,merge,r4')['r4'])
        self.assertTrue(self.parse(gate='ready,merge,manual')['manual'])
        self.assertTrue(self.parse(form='old',gate='ready,merge,r4')['r4'])
        gate=object.__new__(g.Gate);gate.args=args()
        record=good_record();record['r4']=dict(outcome='not-required',evidence=[])
        r4=self.parse(gate='ready,merge,manual,r4',plan=P)['r4']
        with self.assertRaisesRegex(g.GateError,'r4 incomplete'):
            gate.nonci(dict(head=H,base=B,requirements=REQ|dict(r4=r4),server=dict(record=record)))
    def test_mn4_conditions(self):
        new=g.gate_conditions(rebuild_packet(form='new',gate=None,l3='- x\n'))
        self.assertEqual(new,{'Risk':'R3','Final Review Minimum':None,'Human Gate':None,'L3 section':True})
        self.assertNotEqual(new,g.gate_conditions(rebuild_packet(form='new',gate=None)))
        self.assertNotIn('L3 section',g.gate_conditions(rebuild_packet()))
    def test_ph1_ph2_pending_and_sha(self):
        self.assertEqual(self.parse(gate=None)['plan_commit'],'pending')
        gate=object.__new__(g.Gate);gate.args=args()
        with self.assertRaisesRegex(g.GateError,'^Plan Gate incomplete$'):
            gate.nonci(dict(head=H,base=B,requirements=REQ|dict(plan_commit='pending'),server=None))
        gate.nonci(dict(head=H,base=B,requirements=REQ,server=dict(record=good_record())))

class RebuildCLI(unittest.TestCase):
    """PH1/PH2/PH7/MN1/MN4 through the CLI, R2N1..R2N5, CI2, RP1/RP2."""
    setUp=CLI.setUp;tearDown=CLI.tearDown;save=CLI.save;load=CLI.load;run_cli=CLI.run_cli
    def new_packet(self,text_fn,files=()):
        # plan-approve.sh lands on main before the packet: the packet is new-form.
        (self.repo/'scripts').mkdir(exist_ok=True);(self.repo/g.APPROVE).write_text('#!/bin/sh\n')
        self.git('add',g.APPROVE);self.git('commit','-qm','plan-approve.sh on main')
        base=self.git('rev-parse','HEAD');self.state['pr']['base']['sha']=base
        path=self.repo/PKT;path.parent.mkdir(parents=True,exist_ok=True);path.write_text(text_fn('pending'))
        self.git('add',PKT);self.git('commit','-qm','plan-first');plan=self.git('rev-parse','HEAD')
        path.write_text(text_fn(plan));self.git('commit','--allow-empty','-qam','plan-approve');self.head=self.git('rev-parse','HEAD')
        self.state['pr']['head']['sha']=self.head;self.state['runs'][0]['head_sha']=self.head
        self.state['files']=[dict(filename=f,status='modified') for f in files]+[dict(filename=PKT,status='added')]
        self.state['contents'][PKT]=text_fn(plan);self.state['snapshots']={plan:{PKT:text_fn('pending')}}
        self.save();return plan
    def test_ph1_ph2_new_form_cli(self):
        self.new_packet(lambda plan:rebuild_packet(form='new',gate=None))
        status=self.run_cli('status','--packet',PKT)
        self.assertEqual((status['state'],status['blockers']),('Plan Gate',['Plan Gate incomplete']))
        self.assertIn('Plan Gate incomplete',self.run_cli('capture','--packet',PKT,expected=1))
        self.load();self.state['contents'][PKT]=rebuild_packet(form='new',gate=None,plan=P);self.save()
        self.assertNotIn('Plan Gate incomplete',self.run_cli('status','--packet',PKT)['blockers'])
    def test_mn1_workflow_and_mn4_l3_removal(self):
        text=lambda plan,**kw:rebuild_packet(form='new',gate=None,plan=None if plan=='pending' else plan,**kw)
        plan=self.new_packet(lambda plan:text(plan,l3='- PASS\n'),files=('scripts/pr-gate.py',))
        captured=json.loads(Path(self.run_cli('capture','--packet',PKT)['capture']).read_text())['requirements']
        self.assertEqual((captured['minimum'],captured['manual'],captured['r4']),(2,True,False))
        self.load();self.state['contents'][PKT]=text(plan);self.save()
        self.assertIn('approved packet condition changed: L3 section',self.run_cli('status','--packet',PKT,expected=1))
        self.load();self.state['contents'][PKT]=rebuild_packet(form='new',gate='ready,merge,r4',l3='- PASS\n',plan=plan);self.save()
        self.assertIn('approved packet condition changed: Human Gate',self.run_cli('status','--packet',PKT,expected=1))
    def test_ph7_phase_line_in_new_form_rejected(self):
        self.new_packet(lambda plan:rebuild_packet(form='old',plan=None if plan=='pending' else plan))
        self.assertIn('must not have a Phase line',self.run_cli('status','--packet',PKT,expected=1))
    def body(self,text):self.load();self.state['pr']['body']=text;self.save()
    def diff(self,*names):self.load();self.state['files']=[dict(filename=n,status='modified') for n in names];self.save()
    def test_r2n1_r2n3_r2_route(self):
        self.body('Risk: R2（目視: 不要）');self.diff('src/features/x/view.tsx')
        self.assertIn('workflow record missing',self.run_cli('status','--risk','R2')['blockers'])
        capture=json.loads(Path(self.run_cli('capture','--risk','R2')['capture']).read_text())['requirements']
        self.assertEqual(capture,dict(risk='R2',plan_commit=None,amendments=[],minimum=1,manual=False,r4=False))
        self.body('Risk: R2（目視: 要）')
        capture=self.run_cli('capture','--risk','R2','--manual','required')['capture']
        self.run_cli('record','--risk','R2','--manual','required','--capture',capture,'--kind','review','--review-stage','broad',
                     '--pass-model','opus','--run-ref','r','--evidence','https://example.invalid/r','--outcome','pass',
                     '--reviewed-head',self.head,'--pr-reviews','0')
        self.assertEqual(self.run_cli('status','--risk','R2','--manual','required')['blockers'],['manual incomplete'])
    def test_r2n2_r2n4_refused_paths(self):
        # D-185: the DEV_WORKFLOW refusal by file name became the pair in Protected (inside the markers stops, outside
        # passes R2); scripts/pr-gate.py is now refused as a protected path, named in the reason.
        cases=[('R2','weird/x.bin','unknown=true'),('R0','weird/x.bin','unknown=true'),
               ('R1','src-tauri/src/db/migration.rs','src-tauri/src/db/migration.rs'),('R2','src-tauri/src/db/schema_v12.rs','schema_v12.rs'),
               ('R0','src-tauri/src/db/migration_tx.rs','migration_tx.rs'),('R0','package.json','package.json'),('R1','.npmrc','.npmrc'),
               ('R2','package-lock.json','package-lock.json'),('R1','scripts/pr-gate.py','scripts/pr-gate.py')]
        for risk,path,reason in cases:
            with self.subTest(risk=risk,path=path):
                self.body(f'Risk: {risk}（目視: 不要）');self.diff(path)
                error=self.run_cli('status','--risk',risk,expected=1)
                self.assertIn(reason,error);self.assertIn('R3 の packet で起票する',error)
        self.load();self.state['contents']['AGENTS.md']=AGENTS_TEXT;self.save()  # D-185: a defined file carries its markers
        for risk,path in (('R2','src-tauri/src/stock.rs'),('R2','src/features/x/view.tsx'),('R0','AGENTS.md'),
                          ('R1','docs/templates/plan-packet.md'),('R0','.github/pull_request_template.md')):
            with self.subTest(accepted=path):
                self.body(f'Risk: {risk}（目視: 不要）');self.diff(path)
                self.run_cli('status','--risk',risk)
        self.body('Risk: R2（目視: 不要）');self.load();self.state['files']=[dict(filename=PKT,status='added')];self.save()
        self.assertIn('R2+ active packet requires --packet',self.run_cli('status','--risk','R2',expected=1))
    def test_r2n5_body_risk_line(self):
        for body in ('','Risk: R1（目視: 不要）','Risk: R0（目視: 要）','Risk: R0 (目視: 不要)',
                     'Risk: R0（目視: 不要）\nRisk: R0（目視: 不要）','Risk: R0（目視: 不要） extra'):
            with self.subTest(body=body):
                self.body(body);self.assertIn('Risk',self.run_cli('status',expected=1))
        self.body('<!-- Risk: R2（目視: 要） -->\nRisk: R0（目視: 不要）\r\n');self.assertEqual(self.run_cli('status')['blockers'],[])
    def test_ci2_same_head_draft_run(self):
        self.assertEqual(self.load()['pr']['draft'],True)
        self.assertEqual(self.run_cli('status')['blockers'],[])  # a Draft pull_request run with Merge gate counts
        self.load();self.state['runs'][0]['head_sha']='e'*40;self.save()
        self.assertIn('CI run absent',' '.join(self.run_cli('status')['blockers']))
        self.load();self.state['runs'][0]['head_sha']=self.head;self.state['checks'][0]['name']='Draft (no merge evidence)';self.save()
        self.assertIn('Merge gate missing',' '.join(self.run_cli('status')['blockers']))
    def report(self,text):
        path=self.root/'report.txt';path.write_text(text);return str(path)
    def test_rp1_rp2_report(self):
        self.body('Risk: R2（目視: 不要）');self.diff('src/features/x/view.tsx')
        common=('--risk','R2','--kind','review','--review-stage','broad','--pass-model','opus','--run-ref','r',
                '--evidence','https://example.invalid/r','--outcome','pass','--pr-reviews','0')
        capture=self.run_cli('capture','--risk','R2')['capture']
        for text in ('summary\n',f'REVIEWED_HEAD={self.head}\nREVIEWED_HEAD={self.head}\n','REVIEWED_HEAD=abc\n',f'REVIEWED_HEAD={self.head.upper()}\n'):
            with self.subTest(text=text):
                self.run_cli('record',*common,'--capture',capture,'--report',self.report(text),expected=2)
        self.run_cli('record',*common,'--capture',capture,'--report',self.report(f'REVIEWED_HEAD={self.head}\n'),'--reviewed-head',self.head,expected=2)
        self.assertIn('reviewed head differs from capture head',
                      self.run_cli('record',*common,'--capture',capture,'--report',self.report(f'REVIEWED_HEAD={OLD}\n'),expected=1))
        self.assertEqual(self.load()['comments'],[])
        self.run_cli('record',*common,'--capture',capture,'--report',self.report(f'notes\nREVIEWED_HEAD={self.head}\n'))
        self.assertEqual(len(self.load()['comments']),1)

if __name__=='__main__':unittest.main()
