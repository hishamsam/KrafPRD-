#!/usr/bin/env bash
# Full pipeline smoke test against the running SpecKraf server + mock LLM.
set -euo pipefail
B=${B:-http://localhost:8799/api}
BYOM='{"useServerDefault":false,"provider":"openai","protocol":"openai","baseUrl":"http://127.0.0.1:8899/v1","apiKey":"sk-mock","model":"mock-large","prdModel":"mock-prd","requiresKey":true}'

PLAN=$(curl -s -X POST $B/plan/create -H 'Content-Type: application/json' \
  -d "{\"idea\":\"Sistem tempahan klinik pergigian dengan kalendar doktor, notifikasi SMS dan deposit\",\"language\":\"ms\",\"byom\":$BYOM}" \
  | python3 -c "import sys,json;print(json.load(sys.stdin)['planId'])")
echo "planId=$PLAN"

echo "== 1. questions =="
curl -s -X POST $B/plan/questions -H 'Content-Type: application/json' -d "{\"planId\":\"$PLAN\",\"byom\":$BYOM}" \
  | python3 -c "import sys,json;d=json.load(sys.stdin);print('questions:',len(d['questions']),'| types:',[q['type'] for q in d['questions']],'| options:',len(d['questions'][0].get('options',[])))"

echo "== 2. tech recommend =="
curl -s -X POST $B/plan/tech/recommend -H 'Content-Type: application/json' -d "{\"planId\":\"$PLAN\",\"byom\":$BYOM}" \
  | python3 -c "import sys,json;d=json.load(sys.stdin);print({k:d[k] for k in ('frontend','backend','database','deployment')})"

echo "== 3. roadmap generate =="
curl -s -X POST $B/plan/roadmap/generate -H 'Content-Type: application/json' -d "{\"planId\":\"$PLAN\",\"byom\":$BYOM}" \
  | python3 -c "import sys,json;d=json.load(sys.stdin);print('status:',d['status'],'| title:',d['title'],'| features:',len(d['features']),'| subs:',len(d['subFeatures']))"

echo "== 4. PRD stream =="
curl -s -N -X POST $B/plan/generate -H 'Content-Type: application/json' -d "{\"planId\":\"$PLAN\",\"byom\":$BYOM}" \
  -o /tmp/opencode/prd-stream.txt
python3 - <<'PY'
text = open('/tmp/opencode/prd-stream.txt').read()
print('chars:', len(text), '| has heading:', text.startswith('# '), '| has continued section 9:', '## 9.' in text)
PY

echo "== 5. plan after PRD =="
curl -s $B/plan/$PLAN | python3 -c "
import sys,json
d=json.load(sys.stdin)
p=d['plan']
print('status:',p['status'],'| title:',p['title'],'| step:',p['step'],'| versions:',len(p['versions']),'| features:',len(d['features']),'| chat:',len(d['chatMessages']))
"

echo "== 6. chat revise (SSE) =="
curl -s -N -X POST $B/plan/chat -H 'Content-Type: application/json' \
  -d "{\"planId\":\"$PLAN\",\"byom\":$BYOM,\"messages\":[{\"role\":\"user\",\"content\":\"Tambah keperluan audit log\"}]}" \
  -o /tmp/opencode/chat-stream.txt -m 20
python3 - <<'PY'
raw = open('/tmp/opencode/chat-stream.txt').read()
import json
events = []
for block in raw.split('\n\n'):
    for line in block.splitlines():
        if line.startswith('data:'):
            payload = line[5:].strip()
            if payload and payload != '[DONE]':
                try: events.append(json.loads(payload))
                except Exception: pass
types = [e.get('type') for e in events]
print('events:', len(events), '| types:', sorted(set(types)), '| done:', '[DONE]' in raw)
PY

echo "== 7. task generation + SSE progress =="
( curl -s -N "$B/plan/generation/stream?planId=$PLAN" -o /tmp/opencode/gen-stream.txt -m 8 & )
sleep 1
curl -s -X POST $B/plan/generation/start -H 'Content-Type: application/json' -d "{\"planId\":\"$PLAN\",\"byom\":$BYOM}" \
  | python3 -c "import sys,json;d=json.load(sys.stdin);print('job:',d['jobId'][:8],d['status'])"
sleep 3
curl -s "$B/plan/generation/status?planId=$PLAN" | python3 -c "import sys,json;d=json.load(sys.stdin);print('status:',d['status'],'| steps:',[s['state'] for s in d['steps']],'| error:',d.get('error'))"
curl -s "$B/plan/tasks/list?planId=$PLAN" | python3 -c "import sys,json;d=json.load(sys.stdin);print('tasks:',len(d['tasks']),'| first:',d['tasks'][0]['title'] if d['tasks'] else None)"
echo "sse events captured: $(grep -c '^event:' /tmp/opencode/gen-stream.txt || true)"

echo "== 8. task status update =="
TASK=$(curl -s "$B/plan/tasks/list?planId=$PLAN" | python3 -c "import sys,json;print(json.load(sys.stdin)['tasks'][0]['id'])")
curl -s -X PATCH $B/plan/tasks/$TASK/status -H 'Content-Type: application/json' -d '{"status":"done"}' \
  | python3 -c "import sys,json;print('status:',json.load(sys.stdin)['task']['status'])"

echo "== 9. regeneration keeps task linkage =="
curl -s -X PUT $B/plan/$PLAN/roadmap -H 'Content-Type: application/json' \
  -d '{"title":"Tempahan Klinik Pergigian","features":[{"name":"Tempahan Janji Temu","summary":"a"},{"name":"Rekod Pesakit","summary":"b"},{"name":"Integrasi WhatsApp","summary":"c"}],"subFeatures":[{"name":"Kalendar Doktor","summary":"x","parentName":"Tempahan Janji Temu"}]}' \
  | python3 -c "import sys,json;d=json.load(sys.stdin);print('features:',len(d['features']),'| tasks kept:',len(d['tasks']),'| linked:',sum(1 for t in d['tasks'] if t['featureId']))"

echo "== 10. cleanup =="
curl -s -X DELETE $B/plan/$PLAN | head -c 40; echo
