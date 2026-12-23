# Forge mascot

One source, and the website's files built from it.

| File | What it is |
| --- | --- |
| `mascot.frames` | The frames. Edit this. |
| `build.py` | Regenerates every output below. Run `python3 docs/mascot/build.py`. |
| `../src/components/forge-mascot.js` | Website component `<forge-mascot>`, no dependencies. |
| `../public/logo.svg`, `../public/favicon.svg` | Static logo (site header) and favicon, from the final frame's pixels. |

## Editing frames

Frames are drawn in pixels: `#` filled, `.` empty. Every 2 pixel rows become 1 line of half-block characters. Each frame starts with `@ <seconds>`, the last one is the logo, and `@ blink` is the logo with eyes closed, used for blinking. All frames must be the same height; `build.py` stops with an error if not.

## Website (Starlight / Astro)

`build.py` writes `forge-mascot.js` straight into `docs/src/components/`. In any `.astro` or `.mdx` page:

```astro
<script>import "../components/forge-mascot.js";</script>
<forge-mascot></forge-mascot>
```

Each mascot blinks at random intervals after the intro. Add `no-blink` to turn that off.

The mascot uses the surrounding text color, so it follows Starlight's light and dark themes. Size it with `font-size`:

```css
forge-mascot { font-size: 2rem; color: var(--sl-color-accent); }
```

Attributes: `static` shows only the logo, `loop` replays continuously, `label="..."` sets the accessible name. Clicking it replays the animation, and visitors with reduced motion enabled see the logo without animation.
