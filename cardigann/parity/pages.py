"""Pages that hold what a definition looks for, for sites nobody here can sign in to."""

import json
import re
from html import escape

from sample import value

ROWS = 3
VOID = {"img", "input", "br", "hr", "meta", "link"}
TEMPLATE = re.compile(r"\{\{\s*if[^}]*\}\}(.*?)(?:\{\{\s*else\s*\}\}(.*?))?\{\{\s*end\s*\}\}", re.S)
TOKEN = re.compile(
    r"""(?P<comb>\s*[>+~]\s*|\s+)|(?P<tag>[\w*-]+)|\#(?P<id>[\w-]+)|\.(?P<cls>[\w-]+)
    |\[\s*(?P<attr>[\w:-]+)\s*(?:(?P<how>[*^$~|!]?=)\s*(?P<val>"[^"]*"|'[^']*'|[^\]]*))?\s*\]
    |:(?P<pseudo>[\w-]+)(?P<open>\()?""",
    re.X,
)


class Unsupported(Exception):
    pass


def plain(text):
    """The definition's own defaults leave most conditions false."""
    before = None
    while before != text:
        before, text = text, TEMPLATE.sub(lambda m: m[2] or "", text)
    if "{{" in text:
        raise Unsupported(text)
    return text


def until_closed(text, start):
    depth, quote = 1, None
    for i in range(start, len(text)):
        c = text[i]
        if quote:
            quote = None if c == quote else quote
        elif c in "\"'":
            quote = c
        elif c == "(":
            depth += 1
        elif c == ")":
            depth -= 1
            if not depth:
                return i
    raise Unsupported(text)


def alternatives(selector):
    parts, depth, quote, at = [], 0, None, 0
    for i, c in enumerate(selector):
        if quote:
            quote = None if c == quote else quote
        elif c in "\"'":
            quote = c
        elif c in "([":
            depth += 1
        elif c in ")]":
            depth -= 1
        elif c == "," and not depth:
            parts.append(selector[at:i])
            at = i + 1
    return [p.strip() for p in [*parts, selector[at:]] if p.strip()]


def compounds(selector):
    """[(combinator, needs)], where needs says what the element must be."""
    selector = selector.strip()
    out = [("", need())]
    i = 0
    while i < len(selector):
        m = TOKEN.match(selector, i)
        if not m:
            raise Unsupported(selector)
        i = m.end()
        want = out[-1][1]
        if m["comb"]:
            out.append((m["comb"].strip() or " ", need()))
        elif m["tag"]:
            want["tag"] = None if m["tag"] == "*" else m["tag"].lower()
        elif m["id"]:
            want["attrs"]["id"] = ("=", m["id"])
        elif m["cls"]:
            want["classes"].append(m["cls"])
        elif m["attr"]:
            want["attrs"][m["attr"].lower()] = (m["how"] or "", (m["val"] or "").strip("\"'"))
        else:
            argument = None
            if m["open"]:
                end = until_closed(selector, i)
                argument, i = selector[i:end].strip(), end + 1
            pseudo(want, m["pseudo"], argument)
    if len(out) > 1 and out[0][0] == "" and out[0][1] == need():
        out.pop(0)
    return out


def need():
    return {"tag": None, "attrs": {}, "classes": [], "text": None, "has": [], "nth": None, "last": None}


def pseudo(want, name, argument):
    if name in ("contains", "contains-own", "icontains"):
        want["text"] = argument.strip("\"'")
    elif name == "has":
        want["has"].append(alternatives(argument)[0])
    elif name == "first-child":
        want["nth"] = 1
    elif name == "last-child":
        want["last"] = 1
    elif name in ("nth-child", "nth-of-type", "nth-last-child", "nth-last-of-type"):
        m = re.fullmatch(r"(?:\d*n\s*\+\s*)?(\d+)", argument)
        number = int(m[1]) if m else 2
        want["last" if "last" in name else "nth"] = number
    elif name not in ("not", "root", "scope", "first-of-type", "last-of-type"):
        raise Unsupported(":" + name)


class Node:
    def __init__(self, tag, parent=None):
        self.tag, self.parent = tag, parent
        self.attrs, self.children, self.text = {}, [], ""
        self.set = {}

    def add(self, tag):
        child = Node(tag, self)
        self.children.append(child)
        return child

    def html(self, xml=False):
        attrs = "".join(f' {k}="{escape(str(v))}"' for k, v in self.attrs.items())
        if self.tag in VOID and not xml:
            return f"<{self.tag}{attrs}>"
        inner = escape(self.text, quote=False) + "".join(c.html(xml) for c in self.children)
        return f"<{self.tag}{attrs}>{inner}</{self.tag}>"

    def could_be(self, want):
        if want["tag"] and want["tag"] != self.tag:
            return False
        if want["text"] and want["text"] not in self.text:
            return False
        for name, (how, wanted) in want["attrs"].items():
            if how == "!=" and self.attrs.get(name) != wanted:
                continue
            if name not in self.attrs or not fits(self.attrs[name], how, wanted):
                return False
        return set(want["classes"]) <= set(self.attrs.get("class", "").split())


def fits(text, how, wanted):
    return {
        "": True,
        "=": text == wanted,
        "!=": text != wanted,
        "^=": text.startswith(wanted),
        "$=": text.endswith(wanted),
        "*=": wanted in text,
        "~=": wanted in text.split(),
        "|=": text == wanted or text.startswith(wanted + "-"),
    }[how]


def bend(text, how, wanted):
    """The text, changed as little as the selector allows."""
    if fits(text, how, wanted):
        return text
    if how in ("^=", "*=") and (query := re.search(r"([\w\[\]]+)=([^=&]*)$", text)):
        if wanted.endswith(query[1] + "="):
            return wanted + query[2]
        if "=" in wanted:
            return f"{wanted}{'1' if wanted.endswith('=') else ''}&{query[0]}"
        return f"{wanted}{'' if '?' in wanted else '?'}{query[0]}"
    if how == "^=":
        return wanted + text
    if how == "$=":
        return text + wanted
    if how == "*=":
        return wanted + text
    return wanted


def place(parent, want, fresh=False):
    """An element under "parent" that is what "want" says, reusing one that already is."""
    tag = want["tag"] or {"table": "tbody", "tbody": "tr", "tr": "td", "ul": "li"}.get(parent.tag, "div")
    if parent.tag == "tr" and tag not in ("td", "th"):
        parent = place(parent, {**need(), "tag": "td"})
    if tag in ("tr", "tbody", "thead") and parent.tag not in ("table", "tbody", "thead"):
        parent = place(parent, {**need(), "tag": "table"})
    if tag in ("td", "th") and parent.tag != "tr":
        parent = place(parent, {**need(), "tag": "tr"})
    if parent.tag == "table" and tag == "tr":
        parent = place(parent, {**need(), "tag": "tbody"})
    if not fresh and not want["nth"] and not want["last"]:
        for child in parent.children:
            if child.could_be({**want, "tag": tag}):
                return dress(child, want)
    if want["nth"]:
        while len(parent.children) < want["nth"]:
            parent.add(tag)
        child = parent.children[want["nth"] - 1]
        child.tag = tag
    elif want["last"]:
        while len(parent.children) < want["last"] + 8:
            parent.add(tag)
        child = parent.children[-want["last"]]
        child.tag = tag
    else:
        child = parent.add(tag)
    return dress(child, want)


def dress(node, want):
    classes = node.attrs.get("class", "").split()
    classes += [c for c in want["classes"] if c not in classes]
    if classes:
        node.attrs["class"] = " ".join(classes)
    for name, (how, wanted) in want["attrs"].items():
        if how == "!=":
            continue
        node.attrs[name] = bend(node.attrs.get(name, ""), how, wanted)
    if want["text"] and want["text"] not in node.text:
        node.text += want["text"]
    for inner in want["has"]:
        build(node, inner.lstrip("> "))
    return node


def build(parent, selector, fresh=False):
    node = parent
    chain = compounds(selector)
    for i, (combinator, want) in enumerate(chain):
        last = fresh and i == len(chain) - 1
        if combinator in ("+", "~"):
            node = place(node.parent, want, True)
        else:
            node = place(node, want, last)
    return node


def put(node, attribute, text, selector):
    if not attribute:
        if text not in node.text:
            node.text = (node.text + " " + text).strip()
        return
    attribute = attribute.lower()
    if held := node.set.get(attribute):
        # Several fields read one address, each a part of its own.
        query = re.search(r"([\w\[\]]+)=[^=&]*$", text)
        if query and f"{query[1]}=" not in held:
            node.attrs[attribute] = node.set[attribute] = f"{held}{'&' if '?' in held else '?'}{query[0]}"
        return
    want = compounds(selector)[-1][1]["attrs"].get(attribute) if selector else None
    node.attrs[attribute] = node.set[attribute] = bend(text, *want) if want else text


def fill(row, fields, n, categories):
    for key, block in fields.items():
        name = key.split("|")[0]
        # Only the second row has the optional things, so both ways are seen.
        if (block.get("optional") or "optional" in key.split("|")[1:]) and n != 2:
            continue
        try:
            if "case" in block:
                parent = build(row, alternatives(plain(block["selector"]))[0]) if block.get("selector") else row
                cases = [c for c in block["case"] if c != "*"]
                if cases and not block.get("selector"):
                    build(parent, alternatives(plain(cases[(n - 1) % len(cases)]))[0])
                elif cases:
                    put(parent, block.get("attribute"), str(cases[(n - 1) % len(cases)]), None)
            elif "selector" in block:
                selector = alternatives(plain(block["selector"]))[0]
                put(build(row, selector), block.get("attribute"), value(name, block, n, categories), selector)
        except Unsupported:
            continue


def site_categories(definition):
    caps = definition.get("caps") or {}
    listed = [str(m["id"]) for m in caps.get("categorymappings") or []]
    return listed or [str(k) for k in caps.get("categories") or {}]


def add_login(body, login):
    form = build(body, login["form"].split(",")[0]) if login.get("form") else body.add("form")
    form.attrs.setdefault("action", "takelogin.php")
    hidden = form.add("input")
    hidden.attrs.update(type="hidden", name="csrf", value="t0ken")
    for name in login.get("inputs") or {}:
        if login.get("selectors"):
            build(form, name).attrs.setdefault("name", "field" + str(len(form.children)))
        else:
            form.add("input").attrs.update(name=name, value="")
    for block in (login.get("selectorinputs") or {}).values():
        if "selector" in block:
            put(build(body, block["selector"]), block.get("attribute"), value("token", block, 1, []), block["selector"])


def signed_out(definition):
    root = Node("html")
    try:
        add_login(root.add("body"), definition["login"])
    except Unsupported:
        pass
    return "<!DOCTYPE html>" + root.html()


def add_mark(body, login):
    """What the definition takes as proof of being signed in."""
    test = ((login or {}).get("test") or {}).get("selector")
    if test:
        build(body, alternatives(plain(test))[0])


def add_download(body, download):
    blocks = [(b, "download/9/file.torrent") for b in download.get("selectors") or []]
    if "infohash" in download:
        blocks = [(download["infohash"]["hash"], "f" * 40)] + blocks
    for block, text in blocks[:2]:
        selector = alternatives(plain(block["selector"]))[0]
        put(build(body, selector), block.get("attribute"), text, selector)


def document(definition, xml=False):
    root = Node("rss" if xml else "html")
    body = root if xml else root.add("body")
    if not xml:
        for add, part in ((add_mark, definition.get("login")), (add_download, definition.get("download") or {})):
            try:
                add(body, part)
            except Unsupported:
                pass
    search = definition["search"]
    selector = alternatives(plain(search["rows"]["selector"]))[0]
    if xml:
        selector = re.sub(r"^rss\s*>?\s*", "", selector)
    for n in range(1, ROWS + 1):
        row = build(body, selector, fresh=True)
        fill(row, search["fields"], n, site_categories(definition))
        for _ in range(int(search["rows"].get("after") or 0)):
            row.parent.add(row.tag)
    page = root.html(xml)
    return ('<?xml version="1.0" encoding="UTF-8"?>' if xml else "<!DOCTYPE html>") + page


def json_path(holder, path, leaf):
    """Makes holder[path] be the leaf, with a dict at each step."""
    steps = [s for s in re.split(r"[.\[\]]+", path.removeprefix("$")) if s]
    for i, step in enumerate(steps):
        final = i == len(steps) - 1
        if isinstance(holder, list):
            if not holder:
                holder.append({})
            if step.isdigit():
                if final:
                    holder[0] = leaf
                else:
                    holder = holder[0]
                continue
            holder = holder[0]
        if final:
            holder.setdefault(step, leaf)
        else:
            follows = [] if steps[i + 1].isdigit() else {}
            holder = holder.setdefault(step, follows)
            if not isinstance(holder, (dict, list)):
                return


def bare(selector):
    return re.sub(r":(not|has|contains)\(.*?\)", "", selector).strip()


def json_answer(definition):
    search = definition["search"]
    rows = search["rows"]
    categories = site_categories(definition)
    inner = rows.get("attribute")
    items = []
    for n in range(1, ROWS + 1):
        outer, item = {}, {}
        for key, block in search["fields"].items():
            if "selector" not in block:
                continue
            try:
                path = bare(alternatives(plain(str(block["selector"])))[0])
            except (Unsupported, IndexError):
                continue
            cases = [c for c in block.get("case") or {} if c != "*"]
            leaf = str(cases[(n - 1) % len(cases)]) if cases else value(key.split("|")[0], block, n, categories)
            leaf = {"True": True, "true": True, "False": False, "false": False}.get(leaf, leaf)
            if isinstance(leaf, str) and leaf.isdigit() and len(leaf) < 16:
                leaf = int(leaf)
            up = path.startswith("..")
            json_path(outer if up else item, path.lstrip("."), leaf)
        if inner:
            json_path(outer, inner, [item] if rows.get("multiple") else item)
            item = outer
        items.append(item)
    answer = {}
    path = bare(plain(rows["selector"])).removeprefix("$").strip(".")
    if path and path != "$":
        json_path(answer, path, items)
    else:
        answer = items
    count = rows.get("count")
    if count and "selector" in count and isinstance(answer, dict):
        json_path(answer, bare(count["selector"]), ROWS)
    return json.dumps(answer)
