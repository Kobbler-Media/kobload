"""Text a site could have written, worked out backwards from what a definition does with it."""

import re
import re._constants as op
import re._parser as parser
from datetime import datetime, timedelta, timezone

NOW = datetime.now(timezone.utc)

VALUES = {
    "title": "The Matrix 1999 S02E03 1080p BluRay x264 Amélie-GRP{n}",
    "size": "1.{n}6 GB",
    "seeders": "1{n}",
    "leechers": "{n}",
    "grabs": "1,23{n}",
    "files": "{n}",
    "imdbid": "tt013309{n}",
    "imdb": "tt013309{n}",
    "infohash": "0123456789abcdef0123456789abcdef0123456{n}",
    "magnet": "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef0123456{n}&dn=x",
    "details": "details/{n}/the-matrix",
    "download": "download/{n}/the-matrix.torrent",
    "year": "1999",
}

DOTNET = [
    ("yyyy", "%Y"), ("yy", "%y"), ("MMMM", "%B"), ("MMM", "%b"), ("MM", "%m"), ("M", "%-m"),
    ("dddd", "%A"), ("ddd", "%a"), ("dd", "%d"), ("d", "%-d"), ("HH", "%H"), ("H", "%-H"),
    ("hh", "%I"), ("h", "%-I"), ("mm", "%M"), ("m", "%-M"), ("ss", "%S"), ("s", "%-S"),
    ("tt", "%p"), ("zzz", "+00:00"), ("zz", "+00"), ("z", "+0"), ("fff", "000"),
]


def when(n):
    return NOW.replace(microsecond=0) - timedelta(days=40 * n + 3, hours=n)


def zone_appended(steps):
    """The zone a definition adds to dates that come without one."""
    for step in steps:
        if step["name"] == "append" and (found := re.fullmatch(r"\s*([+-])(\d\d):?(\d\d)", str(step.get("args")))):
            sign = -1 if found[1] == "-" else 1
            return timezone(sign * timedelta(hours=int(found[2]), minutes=int(found[3])))
    return timezone.utc


def dotnet_date(moment, pattern):
    offset = moment.strftime("%z")
    out, i = "", 0
    while i < len(pattern):
        if pattern[i] in "'\"":
            end = pattern.find(pattern[i], i + 1)
            out += pattern[i + 1 : end]
            i = end + 1
            continue
        if pattern[i] == "\\":
            out += pattern[i + 1 : i + 2]
            i += 2
            continue
        for token, code in DOTNET:
            if pattern.startswith(token, i):
                out += offset[:3] + ":" + offset[3:] if token == "zzz" else moment.strftime(code) if "%" in code else code
                i += len(token)
                break
        else:
            out += pattern[i]
            i += 1
    return out


def matching(pattern, group=None):
    """Text the pattern matches; its first group holds "group" when that fits."""

    def one(node):
        kind, arg = node
        if kind is op.LITERAL:
            return chr(arg)
        if kind is op.NOT_LITERAL or kind is op.ANY:
            return "x"
        if kind is op.IN:
            for inner, value in arg:
                if inner is op.NEGATE:
                    return "x"
                if inner is op.LITERAL:
                    return chr(value)
                if inner is op.RANGE:
                    return chr(value[0] + (1 if value[1] > value[0] else 0))
                if inner is op.CATEGORY:
                    return category(value)
        if kind is op.CATEGORY:
            return category(arg)
        if kind in (op.MAX_REPEAT, op.MIN_REPEAT, op.POSSESSIVE_REPEAT):
            low, high, inner = arg
            return "".join(map(one, inner)) * min(max(low, 1), high)
        if kind is op.SUBPATTERN:
            number, _, _, inner = arg
            if number == 1 and group and re.fullmatch(source(pattern, 1), group):
                return group
            return "".join(map(one, inner))
        if kind is op.BRANCH:
            return "".join(map(one, arg[1][0]))
        return ""

    text = "".join(map(one, parser.parse(pattern)))
    return text if re.search(pattern, text) else None


def category(kind):
    return {op.CATEGORY_DIGIT: "7", op.CATEGORY_SPACE: " ", op.CATEGORY_WORD: "a"}.get(kind, "-")


def source(pattern, number):
    """The text of a group."""
    seen = depth = 0
    start = None
    i = 0
    while i < len(pattern):
        c = pattern[i]
        if c == "\\":
            i += 2
            continue
        if c == "[":
            i = pattern.index("]", i + 2)
        elif c == "(":
            depth += 1
            if pattern[i + 1 : i + 2] != "?" and start is None:
                seen += 1
                if seen == number:
                    start, at = i + 1, depth
        elif c == ")":
            if start is not None and depth == at:
                return pattern[start:i]
            depth -= 1
        i += 1
    return "(?!)"


def value(name, block, n, site_categories):
    """What must be on the page for the block's filters to end in a sensible value."""
    base = re.split(r"[_|]", name)[0]
    text = VALUES.get(base, "x{n}").replace("{n}", str(n))
    if base in ("category", "cat"):
        text = str(site_categories[n % len(site_categories)]) if site_categories else "1"
    if base == "date":
        text = when(n).strftime("%Y-%m-%d %H:%M:%S")
    steps = block.get("filters") or []
    zone = zone_appended(steps)
    for step in reversed(steps):
        args = step.get("args")
        args = [str(a) for a in (args if isinstance(args, list) else [args]) if a is not None]
        if any("{{" in a for a in args):
            continue
        match step["name"], args:
            case "dateparse" | "timeparse", [pattern, *_]:
                text = dotnet_date(when(n).astimezone(zone), pattern)
            case "timeago" | "reltime", _:
                text = f"{n} days, 2 hours ago"
            case "fuzzytime", _:
                text = "yesterday 12:30" if n == 1 else f"{n} hours ago"
            case "querystring", [key]:
                text = f"browse.php?a=1&{key}={text}"
            case "regexp", [pattern]:
                try:
                    text = matching(pattern, text) or text
                except (re.error, IndexError, ValueError):
                    pass
            case "append", [tail]:
                text = text.removesuffix(tail)
            case "prepend", [head]:
                text = text.removeprefix(head)
            case "split", [separator, index]:
                at = int(index)
                parts = ["x"] * max(4, at + 1, -at)
                parts[at] = text
                text = separator.join(parts)
            case "replace", [old, new] if new and old:
                text = text.replace(new, old, 1)
    return text
