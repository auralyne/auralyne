---
name: Contrast Analysis
description: Analyze color contrast: WCAG requirements, contrast ratios, colorblind considerations, and tools.
version: 1.0.0
author: Auralyne
tags: []
---

# Contrast Analysis

## Purpose
Ensure sufficient color contrast — low contrast excludes users with
visual impairments.

## WCAG contrast requirements

### Minimum ratios
- **Normal text** (<18pt or <14pt bold): 4.5:1
- **Large text** (≥18pt or ≥14pt bold): 3:1
- **UI components** (icons, borders): 3:1
- **Graphical objects**: 3:1

### Calculate contrast ratio
```
Contrast ratio = (L1 + 0.05) / (L2 + 0.05)
where L1 = lighter color luminance, L2 = darker color luminance
```

### Tools
- **WebAIM Contrast Checker**: webaim.org/resources/contrastchecker
- **Chrome DevTools**: inspect element → Accessibility tab
- **axe DevTools**: automated contrast checking
- **Stark** (Figma plugin): design-time contrast checking

## Common contrast issues

### Insufficient contrast
```css
/* Bad: light gray on white */
.text {
  color: #999;
  background: #fff;
}
/* Ratio: ~2.8:1 — FAILS WCAG AA */

/* Good: darker gray */
.text {
  color: #666;
  background: #fff;
}
/* Ratio: ~5.7:1 — PASSES WCAG AA */
```

### Color-only information
```html
<!-- Bad: color only -->
<span style="color: red;">Error</span>
<span style="color: green;">Success</span>

<!-- Good: color + icon/text -->
<span class="error"><span aria-hidden="true">⚠</span> Error</span>
<span class="success"><span aria-hidden="true">✓</span> Success</span>
```

## Colorblind considerations

### Common types
- **Protanopia** (red-blind): ~1% of males.
- **Deuteranopia** (green-blind): ~1% of males.
- **Tritanopia** (blue-blind): rare.

### Safe palettes
- Avoid red-green combinations.
- Use blue-orange (safe for most).
- Add patterns/textures alongside colors.
- Test with colorblind simulators.

## Testing checklist

- [ ] All text meets 4.5:1 (or 3:1 for large text).
- [ ] UI components meet 3:1.
- [ ] No information conveyed by color alone.
- [ ] Tested with colorblind simulator.
- [ ] Tested in high contrast mode.
- [ ] Focus indicators have sufficient contrast.
