"""Daily public ask observations, isolated from the original market-reference series.
Only allowlisted HTTPS pages. No credentials, APIs, wallet or network transactions.
"""
import argparse, hashlib, json, os, re, shutil, subprocess, sys, time
from contextlib import contextmanager
from datetime import datetime, timezone
from decimal import Decimal
from email.utils import parsedate_to_datetime
from pathlib import Path
from urllib.parse import urlsplit
from urllib.request import Request, build_opener, HTTPRedirectHandler
from urllib.robotparser import RobotFileParser
from precios.snapshot import VisibleText, UA

ROOT = Path(__file__).resolve().parents[1]
CONFIG = ROOT / 'precios/daily-sources.json'
ARCHIVE = ROOT / 'datos-privados/daily-multisource-v1'
LIMIT = 3_000_000

def sha(b): return hashlib.sha256(b).hexdigest()
def encode(x): return json.dumps(x, ensure_ascii=False, separators=(',', ':'), allow_nan=False).encode()
def visible(body, main=False):
    if main:
        match = re.search(r'<main\b[^>]*>(.*?)</main>', body, re.S)
        if not match: raise ValueError('Visible product section missing')
        body = match.group(1)
    p = VisibleText(); p.feed(body)
    return ' '.join(' '.join(p.parts).split())

def terms_text(source, body):
    text = visible(body)
    if source == 'tcg-thailand':
        text = text[text.index('1. การยอมรับข้อตกลง'):text.index('เรามุ่งมั่นที่จะผลักดัน')].strip()
    return text

def money(value):
    d = Decimal(str(value))
    if not d.is_finite() or d <= 0 or d != d.quantize(Decimal('.01')): raise ValueError('Invalid positive THB price')
    return format(d, '.2f')

def visible_price(text, price):
    values = re.findall(r'฿\s*([0-9][0-9,]*(?:\.[0-9]{1,2})?)', text)
    return Decimal(price) in [Decimal(x.replace(',', '')) for x in values]

def next_payload(body, field):
    found = []
    for m in re.finditer(r'self\.__next_f\.push\((\[\s*1\s*,\s*"(?:[^"\\]|\\.)*"\s*\])\)', body):
        stream = json.loads(m.group(1))[1]
        for at in re.finditer('"' + field + '":', stream):
            obj, _ = json.JSONDecoder().raw_decode(stream[at.end():].lstrip()); found.append(obj)
    if len(found) != 1: raise ValueError('Missing or ambiguous public ' + field)
    return found[0]

def parse_cardstreet(body, edition, url):
    card = next_payload(body, 'initialCard'); wanted = url.rsplit('/', 1)[1]
    if card.get('id') != wanted or card.get('number') != edition['number'] or card.get('language') != 'th' or card.get('set', '').lower() != '30th celebration':
        raise ValueError('Wrong Cardstreet edition')
    listings = next_payload(body, 'initialListings')
    if not isinstance(listings, list): raise ValueError('Unsupported listing payload')
    rows = []
    for r in listings:
        c = r.get('card_data', {})
        if r.get('card_id') != wanted or c.get('number') != edition['number'] or c.get('language') != 'th': continue
        if r.get('condition') != 'Near Mint' or r.get('is_graded') is not False or r.get('status') != 'active': continue
        # Explicitly damaged/annotated listings must be reviewed manually.
        if r.get('description') or r.get('notes'): continue
        if 'quantity' in r and (not isinstance(r['quantity'],int) or r['quantity']<=0): continue
        rows.append((Decimal(money(r['price'])), str(r['id'])))
    if not rows: raise ValueError('No visible active raw NM ask')
    price, listing = min(rows); price = money(price)
    text = visible(body)
    if edition['number'] not in text or not visible_price(text, price): raise ValueError('Ask not corroborated on visible page')
    return {'priceThb': price, 'listingId': listing, 'visibleEligibleListings': len(rows)}

def nuxt_data(body):
    m = re.search(r'<script[^>]*id="__NUXT_DATA__"[^>]*>(.*?)</script>', body, re.S)
    if not m: raise ValueError('Missing public Nuxt payload')
    a = json.loads(m.group(1)); memo = {}; visiting = set()
    def read(i, depth=0):
        if not isinstance(i, int) or depth > 60: raise ValueError('Invalid public payload reference')
        if i == -1: return None
        if i < 0 or i >= len(a): raise ValueError('Unsupported public payload sentinel')
        if i in memo: return memo[i]
        if i in visiting: raise ValueError('Cyclic public payload')
        visiting.add(i); x = a[i]
        if isinstance(x, dict): out = {k: read(v, depth+1) for k, v in x.items()}
        elif isinstance(x, list):
            if x and isinstance(x[0], str):
                if x[0] not in ('ShallowReactive','Reactive','Ref','EmptyRef','Set'): raise ValueError('Unsupported public payload wrapper')
                out = read(x[1], depth+1) if len(x) == 2 else []
            else: out = [read(v, depth+1) for v in x]
        else: out = x
        visiting.remove(i); memo[i] = out; return out
    # Parse only public page data; never inspect account state in the payload.
    root = a[1]
    if not isinstance(root, dict) or 'data' not in root: raise ValueError('Unknown Nuxt structure')
    return read(root['data'])

def parse_tcg(body, edition, url):
    data = nuxt_data(body)
    values = [v.get('data') for v in data.values() if isinstance(v, dict)]
    wanted = url.rsplit('/',1)[1]
    matches = [v for v in values if isinstance(v,dict) and v.get('id') == wanted and 'code' in v]
    if len(matches) != 1: raise ValueError('Missing or ambiguous TCG product')
    card = matches[0]
    if card.get('code') != edition['number'] or card.get('set_code') != 'MA6 T' or card.get('set') != '30th Celebration' or card.get('type') != 'CARD': raise ValueError('Wrong TCG edition')
    if card.get('is_pre_order') is not False or card.get('is_display_for_buy') is not False: raise ValueError('Not an active sale product')
    stocks = [v['stocks'] for v in values if isinstance(v,dict) and 'stocks' in v]
    if len(stocks) != 1: raise ValueError('Missing or ambiguous sale stocks')
    rows = []
    for r in stocks[0]:
        if r.get('condition_name') != 'Near Mint (NM)' or r.get('printing_name') not in ('',None) or not isinstance(r.get('quantity'),int) or r['quantity'] <= 0: continue
        if r.get('description') or r.get('notes'): continue
        if 'quantity' in r and (not isinstance(r['quantity'],int) or r['quantity']<=0): continue
        rows.append((Decimal(money(r['price'])), str(r['id'])))
    if not rows: raise ValueError('No visible active raw NM ask')
    price, listing = min(rows); price = money(price)
    text = visible(body, main=True)
    if edition['number'] not in text or 'MA6 T' not in text or not visible_price(text, price): raise ValueError('Ask not corroborated on visible product page')
    return {'priceThb': price, 'listingId': listing, 'visibleEligibleListings': len(rows)}

PARSERS = {'cardstreet': parse_cardstreet, 'tcg-thailand': parse_tcg}

class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl): raise ValueError('Redirect requires source review')

class PublicFetcher:
    def __init__(self, allowed, delay=3):
        self.allowed = set(allowed); self.delay = max(3,delay); self.last = 0; self.opener = build_opener(NoRedirect())
    def __call__(self, url):
        if url not in self.allowed or urlsplit(url).scheme != 'https': raise ValueError('URL outside public allowlist')
        time.sleep(max(0, self.delay - (time.monotonic()-self.last)))
        self.last = time.monotonic()
        with self.opener.open(Request(url, headers={'User-Agent':UA,'Accept':'text/html,text/plain','Cache-Control':'no-cache'}), timeout=25) as r:
            if r.geturl() != url: raise ValueError('Unexpected redirect')
            b = r.read(LIMIT+1)
            if len(b)>LIMIT: raise ValueError('Oversized public page')
            if r.status != 200: raise ValueError('Source did not return a public page')
            t = int(time.time()); date = r.headers.get('Date'); age = r.headers.get('Age','0')
            if not date or not age.isdigit(): raise ValueError('Cannot verify response freshness')
            effective = int(parsedate_to_datetime(date).timestamp()) - int(age)
            if effective > t+60: raise ValueError('Source response is from the future')
            # Static robots/terms may legitimately be cached for days. Only price
            # observations are subject to the 24-hour evidence-age check in run().
            return {'body': b.decode('utf-8'), 'observed': t, 'effectiveAt': min(t,effective)}

def checked_policy(source, meta, urls, fetch):
    robots_url = meta['origin'] + '/robots.txt'
    robots = fetch(robots_url); robot = RobotFileParser(); robot.parse(robots['body'].splitlines())
    if not robot.can_fetch(UA,meta['termsUrl']): raise ValueError('Robots disallow terms review')
    terms = fetch(meta['termsUrl'])
    if sha(terms_text(source,terms['body']).encode()) != meta['termsSha256']: raise ValueError('Source terms changed; review required')
    if not all(robot.can_fetch(UA,u) for u in urls): raise ValueError('Robots disallow a configured product')
    delay = robot.crawl_delay(UA) or 0
    if delay > 60: raise ValueError('Source crawl delay needs review')
    if isinstance(fetch,PublicFetcher): fetch.delay=max(fetch.delay,delay)
    return {'robots':robots, 'terms':terms}

def atomic_json(path,value):
    path.parent.mkdir(parents=True,exist_ok=True)
    tmp=path.with_suffix('.tmp');tmp.write_bytes(encode(value));os.replace(tmp,path)

@contextmanager
def exclusive(root):
    root.mkdir(parents=True,exist_ok=True);lock=root/'collector.lock'
    fd=os.open(lock,os.O_CREAT|os.O_EXCL|os.O_WRONLY)
    try:
        os.write(fd,str(os.getpid()).encode());os.close(fd);yield
    finally: lock.unlink()

def node_command():
    if os.name=='nt': return shutil.which('node') or r'C:\Program Files\nodejs\node.exe'
    bundled=ROOT/'.tools/node-v24.23.0-linux-x64/bin/node'
    return str(bundled) if bundled.exists() else (shutil.which('node') or 'node')

def calculate(payload):
    result=subprocess.run([node_command(),str(ROOT/'service/daily-price-source.mjs'),'--build'],input=encode(payload),capture_output=True,timeout=30,check=True)
    return json.loads(result.stdout)

def run(config=None, archive=ARCHIVE, fetch=None, now=None):
    config=config or json.loads(CONFIG.read_text(encoding='utf-8'))
    if config.get('schema')!=1 or len(config.get('policies',[]))!=5 or set(config.get('sources',{}))!=set(PARSERS): raise ValueError('Unexpected source configuration')
    for source, meta in config['sources'].items():
        expected='https://cardstreet.app' if source=='cardstreet' else 'https://www.tcgthailand.com'
        if meta['origin']!=expected or meta['termsUrl']!=expected+('/terms' if source=='cardstreet' else '/term-condition'): raise ValueError('Unreviewed source origin')
    for policy in config['policies']:
        if {x['id'] for x in policy['sources']}!=set(PARSERS) or len(policy['sources'])!=2: raise ValueError('Wrong source set')
        for src in policy['sources']:
            u=urlsplit(src['url']); origin=config['sources'][src['id']]['origin']
            pattern=r'/card/MA6-[0-9]{3}-th' if src['id']=='cardstreet' else r'/product/[0-9a-f-]{36}'
            if u.scheme+'://'+u.netloc!=origin or not re.fullmatch(pattern,u.path) or u.query or u.fragment: raise ValueError('Unreviewed source URL')
    now=now or (lambda:int(time.time())); day=datetime.fromtimestamp(now(),timezone.utc).date().isoformat()
    fingerprint=sha(encode(config)); archive=Path(archive)
    with exclusive(archive):
        series=archive/'series.json'
        if series.exists():
            if json.loads(series.read_text())['configSha256']!=fingerprint: raise ValueError('Frozen series changed; create a new series')
        else: atomic_json(series,{'schema':1,'series':config['series'],'configSha256':fingerprint})
        target=archive/day/'snapshot.json'
        if target.exists():
            saved=json.loads(target.read_text(encoding='utf-8'))
            if saved['configSha256']!=fingerprint: raise ValueError('Daily configuration changed')
            calculate(saved)
            for card in saved['cards']:
                for observation in card['observations']:
                    if observation['status']!='verified': continue
                    check=saved['sourceChecks'].get(observation['sourceId'])
                    if not check or observation['sourceId'] in saved['sourceErrors']: raise ValueError('Unchecked source evidence')
                    for h in [observation['evidenceSha256'],check['robotsEvidenceSha256'],check['termsEvidenceSha256']]:
                        if not re.fullmatch(r'[a-f0-9]{64}',h) or sha((target.parent/(h+'.html')).read_bytes())!=h: raise ValueError('Archived evidence changed')
            return saved,False
        target.parent.mkdir(parents=True,exist_ok=True)
        def evidence(body):
            b=body.encode();h=sha(b);p=target.parent/(h+'.html')
            if p.exists() and p.read_bytes()!=b: raise ValueError('Evidence collision')
            if not p.exists():p.write_bytes(b)
            return h
        urls={i:[next(s['url'] for s in p['sources'] if s['id']==i) for p in config['policies']] for i in PARSERS}
        allowed=[u for a in urls.values() for u in a]+[m['origin']+'/robots.txt' for m in config['sources'].values()]+[m['termsUrl'] for m in config['sources'].values()]
        fetch=fetch or PublicFetcher(allowed);checks={};errors={}
        for source,meta in config['sources'].items():
            try:
                check=checked_policy(source,meta,urls[source],fetch)
                checks[source]={k+'EvidenceSha256':evidence(v['body']) for k,v in check.items()}
            except Exception as e: errors[source]=str(e)[:300]
        cards=[]
        for policy in config['policies']:
            observations=[]
            for src in policy['sources']:
                source=src['id']; obs={'sourceId':source,'sourceUrl':src['url'],'status':'missing'}
                try:
                    if source in errors:raise ValueError(errors[source])
                    response=fetch(src['url']);h=evidence(response['body'])
                    obs['evidenceSha256']=h
                    values=PARSERS[source](response['body'],policy['edition'],src['url'])
                    t=response['observed']
                    if datetime.fromtimestamp(t,timezone.utc).date().isoformat()!=day: raise ValueError('Collection crossed UTC day')
                    if response['effectiveAt']>t or t-response['effectiveAt']>policy['maxAgeSeconds']:raise ValueError('Stale source evidence')
                    obs.update(values,status='verified',edition=policy['edition'],currency='THB',kind='active-ask',available=True,observed=t,effectiveAt=response['effectiveAt'])
                except Exception as e: obs['reason']=str(e)[:300]
                observations.append(obs)
            cards.append({'policy':policy,'observations':observations})
        payload={'schema':1,'method':'automated-public-pages','dateUtc':day,'configSha256':fingerprint,'capturedAt':now(),'sourceChecks':checks,'sourceErrors':errors,'cards':cards,'networkTransactionsEnabled':False,'eligibleForSettlement':False}
        snapshot=calculate(payload)
        # Persist the round once, including incomplete/disputed data. No same-day retries
        # may silently change a previously observed outcome or reread stale prices.
        atomic_json(target,snapshot)
        return snapshot,True

def main():
    snapshot,created=run()
    print(json.dumps({'dateUtc':snapshot['dateUtc'],'created':created,'cards':[{'number':c['frozen']['policy']['edition']['number'],'status':c['result']['status'],'comparisonMeanThb':c.get('comparisonMeanThb'),'sources':[{k:o.get(k) for k in ('sourceId','status','priceThb','reason')} for o in c['observations']]} for c in snapshot['cards']]},ensure_ascii=False,indent=2))
if __name__=='__main__': main()
