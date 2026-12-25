"""One chat turn against a separately started, loopback-only llama-server."""
import http.client
import json
import os
import sys


def post(path, **body):
    conn = http.client.HTTPConnection('127.0.0.1', 18592, timeout=290)
    conn.request('POST', path, json.dumps(body), {'Content-Type': 'application/json'})
    response = conn.getresponse()
    data = response.read()
    conn.close()
    if response.status != 200:
        raise RuntimeError(data.decode())
    return json.loads(data)


prompt = sys.stdin.buffer.read().decode()
score = prompt.split('\nInput:\n', 1)[1]
patch = '--patch' in sys.argv
if patch:
    score = score.rsplit('\nTask:', 1)[0]
tokens = post('/tokenize', content=score, add_special=False)['tokens']
limit = int(os.environ['BENCH_MAX_TOKENS'])
reply = post('/v1/chat/completions', messages=[dict(role='user', content=prompt)],
             temperature=0, seed=17, max_tokens=limit, cache_prompt=patch)
choice = reply['choices'][0]
usage = reply['usage']
output = choice['message']['content']
counts = dict(input_tokens=usage['prompt_tokens'], score_tokens=len(tokens),
              output_tokens=usage['completion_tokens'])
if patch:
    counts['cached_tokens'] = usage.get('prompt_tokens_details', {}).get('cached_tokens')
    if output:
        counts['patch_tokens'] = len(post('/tokenize', content=output, add_special=False)['tokens'])
print(json.dumps(dict(output=output, finish_reason=choice['finish_reason'],
                      model=reply['model'], max_tokens=limit, usage=counts)))
