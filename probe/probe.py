"""Live probe: how Anthropic wants a reply that mixes a phone tool and a
server web search sent back. Prints only block shapes and API answers."""
import json, os, sys, urllib.request, urllib.error, copy

KEY = os.environ["KEY"]
MODEL = os.environ.get("MODEL", "claude-haiku-5-5")
URL = "https://api.anthropic.com/v1/messages"
HEAD = {"x-api-key": KEY, "anthropic-version": "2026-10-21",
        "content-type": "application/json"}
TOOLS = [
    {"name": "search_memory", "description": "Search what the person told you before.",
     "input_schema": {"type": "object", "properties": {"query": {"type": "string"}}, "required": ["query"]}},
    {"name": "browser_open", "description": "Open a page in the phone's browser.",
     "input_schema": {"type": "object", "properties": {"url": {"type": "string"}}, "required": ["url"]}},
]
SERVER = [os.environ.get("SEARCH", "web_search_20260318"), os.environ.get("FETCH", "web_fetch_20260318")]


def call(messages):
    tools = TOOLS + [{"type": SERVER[0], "name": "web_search"}, {"type": SERVER[1], "name": "web_fetch"}]
    body = {"model": MODEL, "max_tokens": 2000, "system": "You are a phone assistant. Use several tools at once when you can.",
            "messages": messages, "tools": tools}
    req = urllib.request.Request(URL, data=json.dumps(body).encode(), headers=HEAD)
    try:
        with urllib.request.urlopen(req, timeout=120) as r:
            return 200, json.loads(r.read())
    except urllib.error.HTTPError as e:
        try:
            msg = json.loads(e.read())["error"]["message"]
        except Exception:
            msg = "?"
        return e.code, msg


def shape(content):
    out = []
    for b in content:
        t = b.get("type")
        bits = [t]
        if "name" in b: bits.append(b["name"])
        if "id" in b: bits.append(b["id"][-6:])
        if "tool_use_id" in b: bits.append("for " + b["tool_use_id"][-6:])
        if "caller" in b: bits.append("caller=" + json.dumps(b["caller"])[:60])
        out.append(" ".join(bits))
    return out


def results_for(content, extra_text=None):
    res = [{"type": "tool_result", "tool_use_id": b["id"], "content": "nothing saved" if b["name"] == "search_memory" else "page opened: Telugu movies list"}
           for b in content if b["type"] == "tool_use"]
    if extra_text:
        res.append({"type": "text", "text": extra_text})
    return res


def unpaired(content):
    have = {b.get("tool_use_id") for b in content if b["type"].endswith("_tool_result")}
    return [b["id"] for b in content if b["type"] == "server_tool_use" and b["id"] not in have]


ASK = "Check my memory for my Sunday plan AND search the web for Telugu movies showing near Gachibowli Hyderabad this Sunday evening, both right now, then open the best booking page in the browser."

for attempt in range(6):
    print(f"\n===== attempt {attempt} =====")
    msgs = [{"role": "user", "content": ASK}]
    code, r1 = call(msgs)
    if code != 200:
        print("first call", code, r1); continue
    print("R1 stop", r1["stop_reason"]); print("\n".join("  " + s for s in shape(r1["content"])))
    if r1["stop_reason"] != "tool_use" or not unpaired(r1["content"]):
        print("no unpaired server use this time"); continue
    a1 = r1["content"]
    # Variant A: as-is, only tool results.
    mA = msgs + [{"role": "assistant", "content": a1}, {"role": "user", "content": results_for(a1)}]
    code, rA = call(mA)
    print("A as-is + results:", code, rA if code != 200 else rA["stop_reason"])
    if code == 200:
        print("\n".join("  " + s for s in shape(rA["content"])))
    # Variant B: as-is plus a joined user text.
    mB = msgs + [{"role": "assistant", "content": a1}, {"role": "user", "content": results_for(a1, "actually make it a Hindi movie")}]
    code, rB = call(mB)
    print("B as-is + results + text:", code, rB if code != 200 else rB["stop_reason"])
    # Variant C: drop the unpaired server use.
    up = set(unpaired(a1))
    a1c = [b for b in a1 if not (b["type"] == "server_tool_use" and b["id"] in up)]
    mC = msgs + [{"role": "assistant", "content": a1c}, {"role": "user", "content": results_for(a1, "actually make it a Hindi movie")}]
    code, rC = call(mC)
    print("C dropped + results + text:", code, rC if code != 200 else rC["stop_reason"])
    mC2 = msgs + [{"role": "assistant", "content": a1c}, {"role": "user", "content": results_for(a1)}]
    code, rC2 = call(mC2)
    print("C2 dropped + results:", code, rC2 if code != 200 else rC2["stop_reason"])
    if not (isinstance(rA, dict)):
        continue
    a2 = rA["content"]
    late = [b for b in a2 if b["type"].endswith("_tool_result") and b.get("tool_use_id") in up]
    print("late results in R2:", len(late))
    if rA["stop_reason"] != "tool_use":
        # Next request needs a following user turn anyway.
        follow = [{"role": "user", "content": "thanks, and anything else?"}]
    else:
        follow = [{"role": "user", "content": results_for(a2)}]
    # D: send history exactly as received.
    mD = mA + [{"role": "assistant", "content": a2}] + follow
    code, rD = call(mD); print("D history as received:", code, rD if code != 200 else rD["stop_reason"])
    if late:
        # E: move late result right after its use, order kept.
        def moved(order_client_last):
            a1e = copy.deepcopy(a1); a2e = [b for b in copy.deepcopy(a2) if b not in late] or [{"type": "text", "text": "…"}]
            for res in late:
                at = next(i for i, b in enumerate(a1e) if b.get("id") == res["tool_use_id"])
                a1e.insert(at + 1, res)
            if order_client_last:
                a1e = [b for b in a1e if b["type"] != "tool_use"] + [b for b in a1e if b["type"] == "tool_use"]
            return msgs + [{"role": "assistant", "content": a1e}, {"role": "user", "content": results_for(a1)},
                           {"role": "assistant", "content": a2e}] + follow
        code, rE = call(moved(False)); print("E moved back, order kept:", code, rE if code != 200 else rE["stop_reason"])
        code, rF = call(moved(True)); print("F moved back, client tool last:", code, rF if code != 200 else rF["stop_reason"])
        # G: drop both the unpaired use and its late result.
        a2g = [b for b in a2 if b not in late] or [{"type": "text", "text": "…"}]
        mG = msgs + [{"role": "assistant", "content": a1c}, {"role": "user", "content": results_for(a1)},
                     {"role": "assistant", "content": a2g}] + follow
        code, rG = call(mG); print("G drop use and late result:", code, rG if code != 200 else rG["stop_reason"])
    break
