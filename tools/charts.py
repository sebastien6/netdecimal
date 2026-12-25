"""One way to save a chart: the interactive HTML page and the PNG, side by side.

``save(fig, "results/parity.png")`` writes ``results/parity.html`` (about 10 KB, loads plotly.js from the CDN so it needs internet, hover shows the values) and
``results/parity.png`` (what the READMEs show). Plotly draws both; the PNG comes from kaleido, which needs a Chrome or Chromium on the machine.
"""

from __future__ import annotations

from pathlib import Path

import plotly.graph_objects as go

FONT = "system-ui, -apple-system, Segoe UI, Roboto, sans-serif"
# The look of the helix project (helix/benchmarks/plots.py): warm off-white page, muted text, dotted grid, title on the left.
INK, MUTED, GRID, BG = "#2b2a28", "#5F5E5A", "#D3D3D3", "#FAFAF9"


def base_layout(fig: go.Figure, *, title: str, width: int, height: int) -> None:
    """The look every chart shares (the helix theme): off-white page, dotted grid, no axis lines, title on the left."""
    fig.update_layout(
        title={"text": title, "x": 0.01, "xanchor": "left", "font": {"size": 15, "color": INK}},
        width=width,
        height=height,
        template="plotly_white",
        paper_bgcolor=BG,
        plot_bgcolor=BG,
        font={"family": FONT, "color": MUTED, "size": 12},
        legend={"bgcolor": "rgba(0,0,0,0)", "borderwidth": 0},
        hoverlabel={"bgcolor": BG, "font": {"family": FONT}},
    )
    for axes in (fig.update_xaxes, fig.update_yaxes):
        axes(gridcolor=GRID, gridwidth=0.5, griddash="dot", zeroline=False, showline=False, ticks="")


def footnote(fig: go.Figure, text: str, *, y: float, x: float = 0, anchor: str = "left", size: int = 11, color: str = MUTED) -> None:
    """Small text under the plot, in paper coordinates (``y`` below 0 is under the axes)."""
    fig.add_annotation(
        text=text.replace("\n", "<br>"), xref="paper", yref="paper", x=x, y=y, showarrow=False, xanchor=anchor, yanchor="top", align=anchor, font={"size": size, "color": color}
    )


def save(fig: go.Figure, png: str | Path, *, scale: int = 2) -> tuple[Path, Path]:
    """Write ``<name>.html`` and ``<name>.png`` for ``png`` (any suffix); returns both paths."""
    png = Path(png).with_suffix(".png")
    html = png.with_suffix(".html")
    png.parent.mkdir(parents=True, exist_ok=True)
    fig.write_html(str(html), include_plotlyjs="cdn", full_html=True)
    fig.write_image(str(png), format="png", scale=scale)
    print(f"HTML: {html}\nPNG:  {png}")
    return html, png
