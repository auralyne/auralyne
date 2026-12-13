---
name: Information Extraction
description: Extract structured data from text: NER, relations, key-value pairs, and LLM-based extraction.
version: 1.0.0
author: Auralyne
tags: []
---

# Information Extraction

## Purpose
Pull structured facts from unstructured text — names, dates, amounts,
entities, relationships.

## Extraction tasks

### Named Entity Recognition (NER)
Token-level classification: PER, ORG, LOC, DATE, MONEY...

```python
# Fine-tuned token classification
model = AutoModelForTokenClassification.from_pretrained(
    'dslim/bert-base-NER')
```

Evaluation: entity-level P/R/F1 (span must match exactly, not just tokens).

### Relation extraction
Entities + relationships between them:
"Apple CEO Tim Cook" → (Apple, CEO, Tim Cook).

### Key-value extraction
Forms, invoices, receipts → {field: value} pairs.
Vision+text models (LayoutLM) for documents; LLM prompting for text.

### Event extraction
"Company X acquired Company Y for $Z" → structured event.

## LLM-based extraction (modern default for complex schemas)

```python
EXTRACTION_PROMPT = '''
Extract the following fields from the text as JSON:
{schema}

Rules:
- Use null for missing fields, never guess
- Dates as ISO 8601
- Money as {"amount": number, "currency": "USD"}

Text: {text}
JSON:'''
```

Validate output against JSON schema; retry once on parse failure;
log failures for prompt iteration.

## Domain challenges

- **Ambiguity**: "May" the month or modal verb? Context usually resolves —
  test edge cases.
- **Coreference**: "he said... he left" — who? Need coreference resolution
  or LLM context.
- **Domain terminology**: fine-tune or provide glossary in prompt.
- **Multilingual**: entity types and formats vary by language.

## Quality gates

- Precision first for automation: wrong extraction is worse than no
  extraction when downstream acts on it.
- Confidence scores per field → route low-confidence to human review.
- Golden set of 100+ documents with expert-labeled extractions.
