---
name: Documentation Translation
description: Translate documentation: between languages, formats, and audience levels while preserving technical accuracy.
version: 1.0.0
author: Auralyne
tags: []
---

# Documentation Translation

## Purpose
Translate technical documentation — between languages, formats, or
audience levels.

## Translation types

### Language translation
English → other languages:
- Maintain technical terms (don't translate "API", "database").
- Adapt examples to local context.
- Use professional translators for important docs.

### Format translation
- Technical spec → user guide.
- API reference → tutorial.
- Formal documentation → quick start.

### Audience translation
- Expert docs → beginner guides.
- Internal docs → public docs.
- Implementation details → conceptual overview.

## Translation principles

### Preserve accuracy
```markdown
# Bad: lost meaning in translation
"The function returns a boolean indicating success."
→ "La fonction retourne un booléen."
(Missing: what "success" means)

# Good: preserved accuracy
"La fonction retourne un booléen indiquant si l'opération a réussi.
True = succès, False = échec."
```

### Adapt, don't literal-translate
```markdown
# Bad: literal translation
"Pull request" → "Demande de tirage" (meaningless)

# Good: adapted term
"Pull request" → "Demande de fusion" or keep "PR" with explanation
```

### Maintain structure
- Same section order.
- Same code examples (with translated comments).
- Same formatting and style.

## Translation workflow

1. **Understand source**: fully grasp the content.
2. **Identify audience**: who will read translation?
3. **Choose approach**: literal vs. adaptive translation.
4. **Translate**: maintain accuracy while adapting.
5. **Review**: technical review for accuracy.
6. **Test**: have target audience review.

## Common challenges

- **Technical terms**: don't translate, or provide both.
- **Cultural references**: adapt examples.
- **Idioms**: replace with equivalent expressions.
- **Formatting**: right-to-left languages, character encoding.
