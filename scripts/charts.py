"""Small SVG charts without any library. One fixed look for the whole report."""

from html import escape

SURFACE, INK, MUTED = "#ffffff", "#191919", "#666666"
GRID, AXIS = "#e7e7e7", "#c2c2c2"
# Neighbours in this order, and 1-3-5, stay distinct with colour blindness.
SERIES = ["#257de0", "#f47230", "#00b894", "#f2a600", "#6a4ce2"]
WIDTH = 760


def ticks_for(largest):
    """About five round steps from zero to at least the largest value."""
    for step in (0.1, 0.2, 0.5, 1, 2, 5, 10, 20, 25, 50, 100, 200, 500, 1000, 2000, 5000):
        if largest <= 6 * step:
            break
    count = 1
    while count * step < largest - 1e-9:
        count += 1
    return [round(i * step, 6) for i in range(count + 1)]


def text(x, y, content, size=12, color=MUTED, anchor="start", weight=400):
    return (f'<text x="{x:.1f}" y="{y:.1f}" font-size="{size}" fill="{color}" '
            f'text-anchor="{anchor}" font-weight="{weight}">{escape(str(content))}</text>')


def document(height, title, subtitle, body):
    head = [text(24, 32, title, 16, INK, weight=600), text(24, 52, subtitle, 12.5)]
    return "\n".join([
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {WIDTH} {height}" '
        f'width="{WIDTH}" height="{height}" role="img" aria-label="{escape(title)}" '
        'font-family="system-ui, -apple-system, \'Segoe UI\', sans-serif">',
        f'<rect width="{WIDTH}" height="{height}" fill="{SURFACE}"/>', *head, *body, "</svg>", ""])


def legend(names, y):
    parts, x = [], 24
    for name, color in zip(names, SERIES):
        parts.append(f'<rect x="{x}" y="{y - 9}" width="10" height="10" rx="2" fill="{color}"/>')
        parts.append(text(x + 16, y, name))
        x += 34 + 6.6 * len(name)
    return parts


def stacked_bars(title, subtitle, rows, parts, axis_title, digits=2):
    """Horizontal bars. rows: [(name, [value of each part])]."""
    left, right, top, pitch, thick = 100, 60, 104, 40, 22
    bottom = top + pitch * len(rows)
    ticks = ticks_for(max(sum(values) for _, values in rows))
    scale = (WIDTH - left - right) / ticks[-1]
    body = legend(parts, 78)
    for tick in ticks:
        x = left + tick * scale
        body.append(f'<line x1="{x:.1f}" y1="{top}" x2="{x:.1f}" y2="{bottom}" '
                    f'stroke="{AXIS if tick == 0 else GRID}"/>')
        body.append(text(x, bottom + 18, f"{tick:,g}", anchor="middle"))
    for i, (name, values) in enumerate(rows):
        y = top + pitch * i + (pitch - thick) / 2
        body.append(text(left - 10, y + thick / 2 + 4, name, 12.5, INK, "end"))
        x, visible = left, [n for n, v in enumerate(values) if v * scale > 2]
        for n, value in enumerate(values):
            if n not in visible:
                continue
            width = value * scale
            gap = 2 if n != visible[-1] else 0  # surface shows between segments
            w = width - gap
            if n == visible[-1]:  # rounded at the free end only
                r = min(4, w / 2)
                body.append(f'<path d="M{x:.1f} {y:.1f}h{w - r:.1f}a{r:.1f} {r:.1f} 0 0 1 {r:.1f} '
                            f'{r:.1f}v{thick - 2 * r:.1f}a{r:.1f} {r:.1f} 0 0 1 -{r:.1f} {r:.1f}'
                            f'h-{w - r:.1f}z" fill="{SERIES[n]}"/>')
            else:
                body.append(f'<rect x="{x:.1f}" y="{y:.1f}" width="{w:.1f}" height="{thick}" '
                            f'fill="{SERIES[n]}"/>')
            x += width
        body.append(text(x + 8, y + thick / 2 + 4, f"{sum(values):,.{digits}f}", 12.5, INK, weight=600))
    body.append(text(left, bottom + 40, axis_title))
    return document(bottom + 56, title, subtitle, body)


def lines(title, subtitle, columns, series, axis_title, unit="%"):
    """series: [(name, [one value per column])]. The lines are named at their
    right ends if those are far enough apart, otherwise in a legend."""
    left, bottom = 56, 340
    ticks = ticks_for(max(max(values) for _, values in series))
    ends = sorted(values[-1] for _, values in series)
    named = all(b - a > ticks[-1] / 10 for a, b in zip(ends, ends[1:]))
    right, top = (110, 84) if named else (48, 104)
    step = (WIDTH - left - right) / (len(columns) - 1)
    scale = (bottom - top) / ticks[-1]
    body = [] if named else legend([name for name, _ in series], 78)
    for tick in ticks:
        y = bottom - tick * scale
        body.append(f'<line x1="{left}" y1="{y:.1f}" x2="{WIDTH - right}" y2="{y:.1f}" '
                    f'stroke="{AXIS if tick == 0 else GRID}"/>')
        body.append(text(left - 8, y + 4, f"{tick:g}{unit}", anchor="end"))
    for i, name in enumerate(columns):
        body.append(text(left + i * step, bottom + 20, name, anchor="middle"))
    for n, (name, values) in enumerate(series):
        points = [(left + i * step, bottom - v * scale) for i, v in enumerate(values)]
        path = " ".join(f"{x:.1f},{y:.1f}" for x, y in points)
        body.append(f'<polyline points="{path}" fill="none" stroke="{SERIES[n]}" '
                    'stroke-width="2" stroke-linejoin="round" stroke-linecap="round"/>')
        body += [f'<circle cx="{x:.1f}" cy="{y:.1f}" r="4" fill="{SERIES[n]}" '
                 f'stroke="{SURFACE}" stroke-width="2"/>' for x, y in points]
    for name, values in series if named else []:
        body.append(text(WIDTH - right + 12, bottom - values[-1] * scale + 4, name, 12.5, INK))
    body.append(text(left, bottom + 44, axis_title))
    return document(bottom + 60, title, subtitle, body)
