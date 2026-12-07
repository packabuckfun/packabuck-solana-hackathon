"""Public Cardstreet observations. Standard library only; no private API."""
import argparse, csv, hashlib, json, re, sys, time
from contextlib import contextmanager
from datetime import datetime, timezone, timedelta
from decimal import Decimal, InvalidOperation, ROUND_HALF_UP
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import urlparse
from urllib.request import Request, urlopen
from urllib.robotparser import RobotFileParser

ROOT = Path(__file__).resolve().parents[1]
UA = "PackABuckPredict/0.1 (user-requested public market research)"
MONEY = Decimal("0.01")

def now_utc():
    return datetime.now(timezone.utc)

def utc_string(dt):
    return dt.isoformat(timespec="seconds").replace("+00:00", "Z")

def parse_utc(value):
    dt = datetime.fromisoformat(value.replace("Z", "+00:00"))
    if dt.tzinfo is None:
        raise ValueError("Observation timestamps must include a UTC offset")
    return dt.astimezone(timezone.utc)

def digest(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode()).hexdigest()

def load_basket(path):
    cards = json.loads(path.read_text(encoding="utf-8-sig"))
    if not 20 <= len(cards) <= 30:
        raise ValueError("Basket must contain 20 to 30 cards")
    seen = set()
    for card in cards:
        if set(card) != {"card", "number", "source_url"}:
            raise ValueError("Basket may contain only public card, number and source_url")
        u = urlparse(card["source_url"])
        if u.scheme != "https" or u.netloc != "cardstreet.app" or not re.fullmatch(r"/card/MA6-[0-9]{3}-th", u.path) or u.query or u.fragment:
            raise ValueError("Only exact public MA6 Thai card URLs are allowed")
        number = u.path.split("-")[-2] + "/130"
        if card["number"] != number or card["source_url"] in seen:
            raise ValueError("Duplicate or mismatched basket card")
        seen.add(card["source_url"])
    return cards

class VisibleText(HTMLParser):
    def __init__(self):
        super().__init__(); self.skip = 0; self.parts = []
    def handle_starttag(self, tag, attrs):
        if tag in ("script", "style"): self.skip += 1
    def handle_endtag(self, tag):
        if tag in ("script", "style"): self.skip = max(0, self.skip - 1)
    def handle_data(self, data):
        if not self.skip and data.strip(): self.parts.append(data.strip())

def parse_cardstreet(body, card):
    # Parse only data embedded in the public page, never /api or private endpoints.
    candidates = []
    decoder = json.JSONDecoder(parse_float=Decimal)
    for match in re.finditer(r'self\.__next_f\.push\((\[\s*1\s*,\s*"(?:[^"\\]|\\.)*"\s*\])\)', body):
        stream = json.loads(match.group(1))[1]
        for start in re.finditer(r'"initialCard":', stream):
            obj, _ = decoder.raw_decode(stream[start.end():].lstrip())
            candidates.append(obj)
    wanted = card["source_url"].rsplit("/", 1)[1]
    valid = [c for c in candidates if c.get("id") == wanted and c.get("language") == "th" and c.get("number") == card["number"]]
    if len(valid) != 1:
        raise ValueError("Exact public card payload missing or ambiguous")
    data = valid[0]
    price = Decimal(str(data.get("marketPrice")))
    if not price.is_finite() or price <= 0:
        raise ValueError("No valid market price")
    if Decimal(str(data.get("prices", {}).get("market"))) != price:
        raise ValueError("Market price fields disagree")
    parser = VisibleText(); parser.feed(body)
    text = " | ".join(parser.parts)
    visible = re.search(r'(?:ภาพรวมตลาด|Market Overview).*?(?:ราคาตลาด|Market Price)\s*\|\s*฿([\d,]+(?:\.\d+)?)', text, re.I)
    if not visible:
        raise ValueError("Visible market-price label missing")
    displayed = Decimal(visible.group(1).replace(",", ""))
    if abs(displayed - price) > Decimal("0.51"):
        raise ValueError("Visible and embedded market prices disagree")
    return {
        "price_thb": str(price.quantize(MONEY, rounding=ROUND_HALF_UP)),
        "source_updated_raw": data.get("prices", {}).get("lastUpdated"),
        "source_name": data.get("thaiName") or data.get("name"),
        "price_field": "initialCard.marketPrice (public page)",
        "source_display_price_thb": str(displayed),
    }

def get_public(url):
    with urlopen(Request(url, headers={"User-Agent": UA}), timeout=30) as response:
        if response.geturl() != url:
            raise ValueError("Unexpected redirect: source needs review")
        if int(response.headers.get("Content-Length", "0")) > 3_000_000:
            raise ValueError("Oversized page")
        raw = response.read(3_000_001)
        if len(raw) > 3_000_000: raise ValueError("Oversized page")
        return raw.decode("utf-8")

def source_policy(cache):
    # Fail closed if source rules cannot be checked; use the manual CSV path.
    policy_dir = cache / "policy"; policy_dir.mkdir(parents=True, exist_ok=True)
    robots_text = get_public("https://cardstreet.app/robots.txt")
    terms = get_public("https://cardstreet.app/terms")
    robot = RobotFileParser(); robot.parse(robots_text.splitlines())
    for name, content in (("robots.txt", robots_text), ("terms.html", terms)):
        (policy_dir / name).write_text(content, encoding="utf-8")
    expected_file = ROOT / "precios/source-policy.json"
    expected = json.loads(expected_file.read_text())
    parser = VisibleText(); parser.feed(terms)
    normalized = " ".join(" ".join(parser.parts).split())
    if hashlib.sha256(normalized.encode()).hexdigest() != expected["terms_text_sha256"]:
        raise ValueError("Source terms changed; review before automatic collection")
    return robot

def fetch_observation(card, cache, day, robot):
    observed = now_utc()
    key = card["source_url"].rsplit("/", 1)[1]
    folder = cache / day; folder.mkdir(parents=True, exist_ok=True)
    metadata = folder / (key + ".json")
    if metadata.exists():
        return json.loads(metadata.read_text()), False
    if not robot.can_fetch(UA, card["source_url"]):
        raise ValueError("Source robots rules do not allow this page")
    body = get_public(card["source_url"])
    values = parse_cardstreet(body, card)
    sha = hashlib.sha256(body.encode()).hexdigest()
    (folder / (key + ".html")).write_text(body, encoding="utf-8")
    observation = {**card, **values, "observed_at_utc": utc_string(observed), "currency": "THB",
                   "status": "verified", "method": "public_page", "evidence_sha256": sha}
    metadata.write_text(json.dumps(observation, ensure_ascii=False, indent=2), encoding="utf-8")
    return observation, True

def manual_observations(path, basket, day):
    with path.open(encoding="utf-8-sig", newline="") as f: rows = list(csv.DictReader(f))
    allowed = {c["source_url"]: c for c in basket}
    result = {}
    for row in rows:
        url = row["source_url"]
        if url not in allowed or url in result:
            raise ValueError("Unknown or duplicate manual source")
        if not row.get("price_thb", "").strip(): continue
        price = Decimal(row["price_thb"])
        if not price.is_finite() or price <= 0 or price != price.quantize(MONEY):
            raise ValueError("Manual price must be positive with at most two decimals")
        observed = parse_utc(row["observed_at_utc"])
        if observed.date().isoformat() != day or observed > now_utc() + timedelta(minutes=1):
            raise ValueError("Manual timestamp must be today in UTC, not in the future")
        if row.get("verified", "").lower() != "true":
            raise ValueError("Manual observations require verified=true")
        result[url] = {**allowed[url], "price_thb": str(price.quantize(MONEY)), "currency": "THB",
                       "observed_at_utc": utc_string(observed), "source_updated_raw": row.get("source_updated_raw") or None,
                       "status": "verified", "method": "manual_public_page", "evidence_sha256": None}
    return result

def make_snapshot(basket, observations, history, captured):
    basket_hash = digest(basket)
    if any(s["basket_sha256"] != basket_hash for s in history):
        raise ValueError("Basket changed after observations started; create a separately named index")
    prices = [o.get("price_thb") for o in observations]
    complete = len(observations) == len(basket) and all(p is not None for p in prices)
    total = sum((Decimal(p) for p in prices), Decimal(0)) if complete else None
    baselines = [s for s in history if s["status"] == "complete"]
    baseline = Decimal(baselines[0]["basket_sum_thb"]) if baselines else total
    level = (Decimal(100) * total / baseline).quantize(MONEY, rounding=ROUND_HALF_UP) if complete else None
    return {"date_utc": captured.date().isoformat(), "captured_at_utc": utc_string(captured),
            "basket_sha256": basket_hash, "status": "complete" if complete else "incomplete",
            "basket_sum_thb": str(total.quantize(MONEY)) if total is not None else None,
            "index": str(level) if level is not None else None,
            "baseline_date_utc": baselines[0]["date_utc"] if baselines else (captured.date().isoformat() if complete else None),
            "observations": observations}

def atomic_json(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    temp = path.with_suffix(path.suffix + ".tmp")
    temp.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    temp.replace(path)

def run_snapshot():
    parser = argparse.ArgumentParser()
    parser.add_argument("--manual", type=Path)
    parser.add_argument("--delay", type=float, default=3.0)
    args = parser.parse_args()
    if args.delay < 3: parser.error("Keep at least 3 seconds between source page requests")
    basket = load_basket(ROOT / "precios/basket.json")
    history_path = ROOT / "precios/historial.json"
    history = json.loads(history_path.read_text()) if history_path.exists() else []
    captured = now_utc(); day = captured.date().isoformat()
    if any(s["date_utc"] == day and s["status"] == "complete" for s in history):
        print("Already complete for " + day + "; no requests or duplicate snapshot."); return
    if any(s["date_utc"] > day for s in history): raise ValueError("History contains future dates")
    cache = ROOT / "datos-privados/source-cache"
    manual = manual_observations(args.manual, basket, day) if args.manual else None
    policy_error = None; robot = None
    if manual is None:
        try: robot = source_policy(cache)
        except Exception as e: policy_error = str(e)
    observations = []
    for card in basket:
        try:
            if manual is not None:
                if card["source_url"] not in manual: raise ValueError("Manual observation missing")
                observation = manual[card["source_url"]]
            else:
                if policy_error: raise ValueError(policy_error)
                observation, fetched = fetch_observation(card, cache, day, robot)
                if fetched: time.sleep(args.delay)
            observations.append(observation)
            print(card["number"] + " verified", flush=True)
        except Exception as e:
            observations.append({**card, "price_thb": None, "currency": "THB", "status": "missing", "reason": str(e),
                                 "observed_at_utc": utc_string(now_utc())})
            print(card["number"] + " missing: " + str(e), flush=True)
    # A retry may replace only today's incomplete attempt; complete days are immutable.
    previous = [s for s in history if s["date_utc"] != day]
    snapshot = make_snapshot(basket, observations, previous, captured)
    atomic_json(history_path, previous + [snapshot])
    atomic_json(ROOT / "web/data/basket.json", basket)
    atomic_json(ROOT / "web/data/history.json", previous + [snapshot])
    print(json.dumps({"date_utc": day, "status": snapshot["status"], "index": snapshot["index"],
                      "verified": sum(o["status"] == "verified" for o in observations), "basket_size": len(basket)}))
    if snapshot["status"] != "complete": sys.exit(2)

@contextmanager
def execution_lock(root=ROOT):
    folder = root / ".cache"
    folder.mkdir(exist_ok=True)
    lock = folder / "snapshot.lock"
    try:
        handle = lock.open("x", encoding="utf-8")
    except FileExistsError:
        raise RuntimeError("Another collection holds snapshot.lock. Inspect it before retrying.")
    try:
        handle.write(utc_string(now_utc()))
        handle.close()
        yield
    finally:
        if not handle.closed: handle.close()
        lock.unlink(missing_ok=True)

def main():
    with execution_lock():
        run_snapshot()

if __name__ == "__main__":
    main()
