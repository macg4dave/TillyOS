# TillyOS visual identity

![TillyOS](logos/tillyos-light.svg)

## Identity
Write **TillyOS** exactly. The primary mark is a custom rounded lowercase t in a rounded square. The wordmark uses a heavier Tilly and a lighter OS. Ruby is the separate character mascot and Dusty is her black cat; do not incorporate cats, cooking imagery, umbrellas or mascots into the core mark. No tagline.

## Palette
![Palette](palette.svg)

| Role | Colour | Hex |
| --- | --- | --- |
| Primary | Lavender | `#8054AD` |
| Alternate | Mulberry | `#BC557D` |
| Alternate | Teal | `#348B85` |
| Alternate | Coral | `#D87858` |
| Dark surface / ink | Aubergine | `#211A29` |
| Light surface | Soft white | `#F7F3FA` |
| Boot surface | Charcoal | `#17141C` |

Use lavender by default. Alternate colours are decorative variants, not status indicators. Use dark ink on light surfaces and white on dark surfaces. Check WCAG contrast for actual text and controls (4.5:1 for normal text, 3:1 for large text and relevant UI boundaries). Do not assume the decorative accent colours meet text contrast requirements.

## Logo usage
Use the appropriate light- or dark-background lockup. Keep aspect ratio and at least one-quarter of the icon tile width as clear space around the visible mark. Prefer the icon alone below 120 px of available horizontal space; inspect at 16, 24, 32 and 48 px. Use the symbolic mark for monochrome panels and recolour it through the host icon theme where supported. Never stretch, rotate, add gradients, shadows, outlines or extra decorations. The logo paths are self-contained and require no fonts.

## Typography and interface
Use the desktop's native sans-serif (for example Cantarell or Noto Sans) and native monospace for technical content. Respect system font scaling, focus indicators, keyboard navigation and light/dark preferences. Prefer standard Debian installer and desktop widgets over custom replacements. Keep error and warning semantics independent of brand colours. Use plain British English, concise labels and no marketing slogans.

## Integration
SVG files are the editable masters. Export PNG only where required by the target component; the branding package build renders icons at 16, 24, 32, 48, 64, 128, 256 and 512 px, so never commit exports. The SVGs already contain transparent padding; avoid double padding when exporting. Use the 1920x1080 splash as an artwork source, not a Plymouth theme by itself. Packaging uses only Debian mechanisms (desktop-base alternatives, hicolor icons, `/usr/share/backgrounds`, GSettings overrides); see [Branding](../docs/BRANDING.md). Do not replace upstream attribution or remove required licence notices.

Example export with librsvg:
```sh
rsvg-convert -w 256 -h 256 icons/tillyos-lavender.svg -o tillyos-256.png
rsvg-convert -w 1920 -h 1080 boot/tillyos-splash.svg -o tillyos-splash.png
```

## Mascots
Ruby and Dusty belong in optional wallpapers, documentation and project material. Keep them out of the default desktop, login, boot splash, installer and system UI. Name files after who appears in them (`ruby-and-dusty-*`, `dusty-*`); reserve `tillyos-*` for logo and abstract artwork. Use only approved source assets and record each picture's source and licence.

## Maintenance
All logo variants must retain the same geometry. Keep source SVGs free of external resources, scripts and embedded fonts. Update the palette and this guide together if brand decisions change. These assets are branding sources; they do not change imagebuilder behaviour or assert hardware support.
