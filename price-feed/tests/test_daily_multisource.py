import copy,json,tempfile,unittest
from pathlib import Path
from unittest.mock import patch
from precios.daily_multisource import (parse_cardstreet,parse_tcg,run,exclusive,checked_policy,sha,terms_text,PublicFetcher,CONFIG,ROOT)

CARD={'set':'MA6','language':'th','number':'146/130','condition':'NM','grading':'raw','variant':'30th Celebration 146/130','name':'Galarian Meowth'}
URL='https://cardstreet.app/card/MA6-146-th'
TCG='https://www.tcgthailand.com/product/01a0a605-23f2-7c85-a049-30e3c24ca189'

def cs(rows=None,number='146/130'):
 card={'id':'MA6-146-th','number':number,'language':'th','set':'30th CELEBRATION'}
 rows=rows if rows is not None else [{'id':'a','card_id':'MA6-146-th','card_data':card,'condition':'Near Mint','is_graded':False,'status':'active','price':100}]
 payload=json.dumps({'initialCard':card,'initialListings':rows})
 return '<main>146/130 ฿100 ฿1</main><script>self.__next_f.push('+json.dumps([1,payload])+')</script>'

def tcg(condition='Near Mint (NM)',qty=1,number='146/130',printing=''):
 data={'product':{'data':{'id':TCG.rsplit('/',1)[1],'code':number,'set_code':'MA6 T','set':'30th Celebration','type':'CARD','is_pre_order':False,'is_display_for_buy':False}},'asks':{'data':{'stocks':[{'id':'a','condition_name':condition,'printing_name':printing,'quantity':qty,'price':'100.00'}]}},'auction':{'data':{'auctions':[{'opening_price':'1.00'}]}}}
 # Encode the public Nuxt pointer-table shape; no executed JavaScript.
 a=[['ShallowReactive',1],{'data':2},['ShallowReactive',3],None]
 def add(v):
  i=len(a);a.append(None)
  if isinstance(v,dict):a[i]={k:add(x) for k,x in v.items()}
  elif isinstance(v,list):a[i]=[add(x) for x in v]
  else:a[i]=v
  return i
 a[3]={k:add(v) for k,v in data.items()}
 return '<main>MA6 T 146/130 ฿100 ฿1</main><script id="__NUXT_DATA__">'+json.dumps(a)+'</script>'

class Parsers(unittest.TestCase):
 def test_public_asks_exclude_market_and_auction(self):
  self.assertEqual(parse_cardstreet(cs(),CARD,URL)['priceThb'],'100.00')
  self.assertEqual(parse_tcg(tcg(),CARD,TCG)['priceThb'],'100.00')
 def test_wrong_edition_fails(self):
  for f,b,u in [(parse_cardstreet,cs(number='103/130'),URL),(parse_tcg,tcg(number='103/130'),TCG)]:
   with self.assertRaisesRegex(ValueError,'edition'):f(b,CARD,u)
 def test_no_available_ungraded_nm_ask(self):
  for b in [tcg(condition='Graded (G)'),tcg(condition='Lightly Played (LP)'),tcg(qty=0),tcg(printing='special')]:
   with self.assertRaisesRegex(ValueError,'No visible'):parse_tcg(b,CARD,TCG)
  for field,value in [('is_graded',True),('status','sold'),('condition','Lightly Played'),('notes','damaged')]:
   row={'id':'a','card_id':'MA6-146-th','card_data':{'number':'146/130','language':'th'},'condition':'Near Mint','is_graded':False,'status':'active','price':100,field:value}
   with self.assertRaises(ValueError):parse_cardstreet(cs([row]),CARD,URL)
 def test_visible_price_required(self):
  for f,b,u in [(parse_cardstreet,cs(),URL),(parse_tcg,tcg(),TCG)]:
   with self.assertRaisesRegex(ValueError,'corroborated'):f(b.replace('฿100','฿101'),CARD,u)
 def test_captured_real_pages(self):
  # Optional retained local evidence; fixtures above remain portable.
  files=[(parse_cardstreet,'datos-privados/source-cache/2026-12-05/MA6-146-th.html',URL),(parse_tcg,'.cache/source-access-20261205/tcg-detail-146.html',TCG)]
  if not any((ROOT/path).exists() for _,path,_ in files):self.skipTest('Raw source HTML is retained locally and not redistributed')
  for f,path,u in files:
   if (ROOT/path).exists(): self.assertGreater(float(f((ROOT/path).read_text(encoding='utf-8'),CARD,u)['priceThb']),0)

class Collection(unittest.TestCase):
 def setUp(self):
  self.cfg=json.loads(CONFIG.read_text(encoding='utf-8'));self.t=1796464800
  self.tmp=tempfile.TemporaryDirectory(dir=ROOT/'.cache');self.root=Path(self.tmp.name)
 def tearDown(self):self.tmp.cleanup()
 def fake_policy(self,*args):return {'terms':{'body':'terms'},'robots':{'body':'robots'}}
 def fake_fetch(self,u):return {'body':'test HTML '+u,'observed':self.t,'effectiveAt':self.t}
 def parser(self,*args):return {'priceThb':'100.00','listingId':'x','visibleEligibleListings':1}
 def test_daily_mean_idempotence_and_frozen_config(self):
  with patch('precios.daily_multisource.checked_policy',side_effect=self.fake_policy),patch.dict('precios.daily_multisource.PARSERS',{'cardstreet':self.parser,'tcg-thailand':self.parser}):
   s,created=run(self.cfg,self.root,self.fake_fetch,lambda:self.t)
   self.assertTrue(created);self.assertEqual(len(s['cards']),5)
   self.assertTrue(all(c['result']['priceThb']=='100.00' for c in s['cards']))
   again,new=run(self.cfg,self.root,lambda u:self.fail('Second same-day request'),lambda:self.t)
   self.assertFalse(new);self.assertEqual(s,again)
   changed=copy.deepcopy(self.cfg);changed['policies'][0]['maxSpreadBps']=6000
   with self.assertRaisesRegex(ValueError,'Frozen'):run(changed,self.root,self.fake_fetch,lambda:self.t)
 def test_missing_source_no_partial_mean(self):
  def policy(source,*args):
   if source=='tcg-thailand':raise ValueError('Source terms changed')
   return self.fake_policy()
  with patch('precios.daily_multisource.checked_policy',side_effect=policy),patch.dict('precios.daily_multisource.PARSERS',{'cardstreet':self.parser,'tcg-thailand':self.parser}):
   s,_=run(self.cfg,self.root,self.fake_fetch,lambda:self.t)
   self.assertTrue(all(c['result']['status']=='incomplete' and c['comparisonMeanThb'] is None for c in s['cards']))
 def test_stale_or_next_day_prices_are_missing(self):
  for shift in [-86401,86400]:
   folder=self.root/str(shift)
   def fetch(u):return {'body':'public '+u,'observed':self.t+max(shift,0),'effectiveAt':self.t+shift}
   with patch('precios.daily_multisource.checked_policy',side_effect=self.fake_policy),patch.dict('precios.daily_multisource.PARSERS',{'cardstreet':self.parser,'tcg-thailand':self.parser}):
    s,_=run(self.cfg,folder,fetch,lambda:self.t)
    self.assertTrue(all(c['result']['status']=='incomplete' for c in s['cards']))
 def test_static_terms_age_does_not_relabel_prices(self):
  meta={'origin':'https://cardstreet.app','termsUrl':'https://cardstreet.app/terms','termsSha256':sha(b'Terms')}
  def fetch(u):return {'body':'User-agent: *\nAllow: /' if u.endswith('robots.txt') else '<p>Terms</p>','observed':self.t,'effectiveAt':self.t-200000}
  self.assertIn('terms',checked_policy('cardstreet',meta,[URL],fetch))
 def test_lock_preserved(self):
  with exclusive(self.root):
   with self.assertRaises(FileExistsError):run(self.cfg,self.root,self.fake_fetch,lambda:self.t)
   self.assertTrue((self.root/'collector.lock').exists())
  self.assertFalse((self.root/'collector.lock').exists())
 def test_robots_and_terms_stop_product_reads(self):
  meta={'origin':'https://cardstreet.app','termsUrl':'https://cardstreet.app/terms','termsSha256':sha(b'Terms')}
  def fetch(u):return {'body':'User-agent: *\nDisallow: /card/' if u.endswith('robots.txt') else '<p>Terms</p>'}
  with self.assertRaisesRegex(ValueError,'Robots'):checked_policy('cardstreet',meta,[URL],fetch)
  def changed(u):return {'body':'User-agent: *\nAllow: /' if u.endswith('robots.txt') else '<p>Changed</p>'}
  with self.assertRaisesRegex(ValueError,'terms changed'):checked_policy('cardstreet',meta,[URL],changed)
 def test_private_urls_rejected_before_http(self):
  fetch=PublicFetcher([URL])
  with self.assertRaisesRegex(ValueError,'allowlist'):fetch('https://cardstreet.app/api/listings')

if __name__=='__main__':unittest.main()
