# @mediaservo/ui — TOKENS (overridable variable inventory = public API)

> v0.2.0 (talk-app T1 / ruling L4). True source: `tokens.css` (default theme) + `themes/{fluent,material}.css` (design-multi-style B3b, semantic-override style).
> **Stability promise**: every variable in this inventory is a public interface — names and semantics are not changed casually; values may be refined per theme (visual level). Removing a name or changing its meaning requires a major version bump plus a migration note in the changelog.

## Contract (4 rules)

1. **Components consume only the semantic layer** (`--ms-color-*` / `--ms-font-*` / `--ms-space-*` / `--ms-radius-*` / `--ms-shadow-*` / `--ms-motion-*` / `--ms-control-*` …); raw hex is **forbidden**, and so is referencing `--ms-palette-*` directly (the palette layer exists for theme values only).
2. **A theme = overriding semantic variables** (precedent: `themes/fluent.css` and `themes/material.css` scope via `html.theme-*`; the default theme's dark mode uses `:root[data-theme="dark"]`, see `tokens.css`).
3. **Consumers may override inside any container scope** (runtime theming, no rebuild):
   ```css
   .my-brand-scope { --ms-color-primary: #7c3aed; --ms-radius-md: 4px; }
   ```
4. **A new variable needs a real consumer** (B8 discipline) and is registered in this inventory in the same change.

## Variable inventory

### Palette layer (palette — for theme values; components must not reference it)
| Prefix | Variables |
|---|---|
| `--ms-palette-blue{,-hi,-ink,-tint}` | prototype electric-blue family (accent) |
| `--ms-palette-green{,-ink,-tint}` / `--ms-palette-amber{,-ink,-tint}` / `--ms-palette-red{,-ink,-tint}` | status colour families |
| `--ms-palette-cyan` / `--ms-palette-violet` | info / meeting accents |
| `--ms-palette-video-{bg,ink,ok,warn,danger}` | overlays used inside the video surface |

### Brand / status (light value <-> dark value)
| Variable | light | dark |
|---|---|---|
| `--ms-color-primary` / `-hover` | blue / blue-hi | blue / blue-ink |
| `--ms-color-primary-soft` / `-soft-border` | `#eef1ff` / `#d8deff` | blue-tint / `#37415a` |
| `--ms-color-danger{,-soft}` | `#e5484d` / `#fdecec` | red / red-tint |
| `--ms-color-success{,-soft}` | `#1f9d55` / `#e6f7ee` | green / green-tint |
| `--ms-color-warning{,-soft}` | `#c97a00` / `#fdf3e2` | amber / amber-tint |

### Text / background / border
| Variable | light | dark |
|---|---|---|
| `--ms-color-text{,-secondary,-tertiary,-muted,-faint,-inverse}` | `#141821/#4a5364/#646e82/#9aa3b2/#9aa3b2/#fff` | `#e7ecf5/#a7b2c5/#7e8ba1/#4e5869/#4e5869/#0b0e14` |
| `--ms-color-bg` / `-surface` / `-surface-subtle` | `#f2f4f8` / `#fff` / `#fff` | `#0b0e14` / `#131824` / `#1b2230` |
| `--ms-color-surface-hover` / `-surface-muted` | `#f1f4f9` / `#e9edf3` | `rgba(255,255,255,.05)` / `#080b11` |
| `--ms-color-border{,-subtle,-strong,-interactive}` | `#e4e8ef/#e4e8ef/#b9c1ce/primary` | `#242c3c/#242c3c/#37415a/primary` |

### Font / spacing / radius / sizes (theme-independent)
`--ms-font-family` (includes the PingFang SC / YaHei CJK stack), `--ms-font-family-mono`, `--ms-font-size-{xs,sm,base,md}`, `--ms-font-weight-{normal,medium,semibold}`, `--ms-font-leading-{tight,normal}`; `--ms-space-1..6` (0.25–1.5rem); `--ms-radius-{sm 4,md 8,lg 10,xl 16,full}`.

### Layout constants (**to be re-defined by the B-shell batch**)
`--ms-size-header-h: 48px`, `--ms-size-sidebar-w: 200px` — still the admin values; the prototype's `--top-h 54 / --nav-w 230` land when the B-shell (shell) batch lands.

### Style-system dimensions (design-multi-style B3a, shared by themes)
`--ms-shadow-1..3`; `--ms-focus-ring-color` (light `#3651d4` / dark blue-ink) + `-width 2px`; `--ms-motion-{duration-fast,duration-base,easing}`; `--ms-control-h-{sm 28,md 34}`; `--ms-icon-size-{sm 16,md 18}`; `--ms-state-layer-{hover,pressed}` (a white overlay in dark mode); `--ms-scrim`; `--ms-layer-01..03` (aliases of surface/subtle/muted); `--ms-transition-fast`.

## Explicitly deferred (not added; waiting for a real consumer)
`*-ink` (text colour on a tint; the prototype has values pending mapping), `--ms-color-info` (cyan family), dark-mode shadow layering (the shared B3a three steps for now).

## Check
`pnpm -C packages/ui check` (PIT-258 guard: any `var(--ms-*)` reference under www/ that is undefined turns red; wired into the `lint` lane).
